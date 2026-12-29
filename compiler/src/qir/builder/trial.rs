//! Circuits that run a single function on chosen inputs, for [`crate::promise`].

use super::*;
use crate::statevector::Wire;

/// A circuit around one function. It is only simulated, never written out.
pub struct Trial {
    pub module: QirModule,
    /// What goes into the function: one wire per digit of `given`, left to right.
    pub inputs: Vec<Wire>,
    /// With `given any`, the other half of the pair that each input belongs to.
    pub references: Vec<Wire>,
    /// The qubits and classical bits of the result, left to right.
    pub outputs: Vec<Wire>,
    /// The numbers, bools and strings of the result. `None` if it depends on a measurement.
    pub values: Vec<Option<String>>,
    /// The values of the classical parameters, as in `angle = 0.5`.
    pub settings: Vec<String>,
}

/// What a function is run on.
pub struct TrialInput<'a> {
    /// One digit for each qubit and classical bit. `None` stands for every input at once: each one
    /// is half of an entangled pair, and the state of all pairs together afterwards tells what the
    /// function does to any input.
    pub digits: Option<&'a [u8]>,
    /// The values of the classical parameters, in order.
    pub values: Vec<&'a Expr>,
}

pub enum TrialError {
    /// The function does not compile.
    Invalid(Vec<Diagnostic>),
    /// It does, but what it returns cannot be told apart by a check.
    Unsupported(String),
}

/// What a value holds, left to right.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Qubit,
    Bit,
    /// Anything that is not a digit: a number, bool or string.
    Value(Type),
}

/// The parts of a value of type `ty`. Registers, arrays, tuples and structs are flattened.
pub fn type_parts(ty: &Type, types: &TypeRegistry) -> Vec<Part> {
    match types.resolve_type(ty) {
        Ok(Type::Qubit) => vec![Part::Qubit],
        Ok(Type::Qreg(size)) => vec![Part::Qubit; size],
        Ok(Type::Cbit) => vec![Part::Bit],
        Ok(Type::Unit) => Vec::new(),
        Ok(Type::Array(inner, size)) => {
            let parts = type_parts(&inner, types);
            let all = std::iter::repeat_n(parts, size);
            all.flatten().collect()
        }
        Ok(Type::Tuple(items)) => items.iter().flat_map(|t| type_parts(t, types)).collect(),
        Ok(Type::Named(name)) => match types.get_struct_def(&name) {
            Some(def) => def
                .fields
                .iter()
                .flat_map(|field| type_parts(&field.ty, types))
                .collect(),
            None => Vec::new(),
        },
        Ok(other) => vec![Part::Value(other)],
        Err(_) => Vec::new(),
    }
}

/// Whether a parameter gets its value by name: `given 0, angle = 0.5`.
pub fn is_setting(ty: &Type, types: &TypeRegistry) -> bool {
    matches!(
        types.resolve_type(ty),
        Ok(Type::Int | Type::Float | Type::Bool | Type::String)
    )
}

/// Whether the result of a function is read from all its parameters, because it returns no qubit or
/// bit, and no parameter is `inout`.
pub fn result_is_params(function: &Function, types: &TypeRegistry) -> bool {
    !function.has_inout()
        && type_parts(&function.return_type, types)
            .iter()
            .all(|part| matches!(part, Part::Value(_)))
}

impl QirBuilder {
    /// Build the circuit for `function`. Without `run`, its inputs are the result.
    ///
    /// [`check_form`](crate::promise::check_form) has accepted the input.
    pub fn build_trial(
        &mut self,
        program: &Program,
        function: &Function,
        input: &TrialInput,
        run: bool,
    ) -> Result<Trial, TrialError> {
        self.add_definitions(program);
        let mut func = QirFunction::new("main", Vec::new(), QirType::Unit);
        let mut trial = Trial {
            module: QirModule::new(&function.name),
            inputs: Vec::new(),
            references: Vec::new(),
            outputs: Vec::new(),
            values: Vec::new(),
            settings: Vec::new(),
        };
        self.scopes = vec![HashMap::new()];
        self.loc = SourceLoc::from(&function.span);
        let result = self.lower_trial(function, input, run, &mut trial, &mut func);
        if !self.errors.is_empty() {
            return Err(TrialError::Invalid(std::mem::take(&mut self.errors)));
        }
        if let Ok(Err(reason)) = result {
            return Err(TrialError::Unsupported(reason));
        }

        func.add_op(QirOp::Return { value: None });
        let numbers = self.cbit_numbers(&func);
        for wire in trial
            .inputs
            .iter_mut()
            .chain(&mut trial.references)
            .chain(&mut trial.outputs)
        {
            if let Wire::Bit(bit) = wire {
                *bit = numbers[*bit].0;
            }
        }
        self.renumber_cbits(&mut func);
        trial.module.add_function(func);
        Ok(trial)
    }

    /// The inner error says why the result cannot be checked.
    fn lower_trial(
        &mut self,
        function: &Function,
        input: &TrialInput,
        run: bool,
        trial: &mut Trial,
        func: &mut QirFunction,
    ) -> Lower<Result<(), String>> {
        let mut digits = input.digits.map(|d| d.iter().copied());
        let mut values = input.values.iter();
        let mut params = HashMap::new();
        for param in &function.params {
            let first = trial.inputs.len();
            let value = if is_setting(&param.ty, &self.types) {
                let Some(expr) = values.next() else {
                    return self.fail(
                        (&param.span).into(),
                        format!("'{}' has no value", param.name),
                        "Give it one, as in `given name = value`",
                    );
                };
                let value = self.eval(expr, func)?;
                let value = self.widen(value, &param.ty);
                trial
                    .settings
                    .push(format!("{} = {}", param.name, text(&value)));
                value
            } else {
                self.trial_input(&param.ty, &param.name, &mut digits, trial, func)
            };
            if param.inout {
                trial.outputs.extend_from_slice(&trial.inputs[first..]);
            }
            Self::name_qubits(&param.name, &value, func);
            params.insert(param.name.clone(), value);
        }
        if !run {
            trial.outputs = trial.inputs.clone();
            return Ok(Ok(()));
        }

        let value = self.inline_body(function, params, (&function.span).into(), func)?;
        if result_is_params(function, &self.types) {
            let qubits = |wire: &&Wire| matches!(wire, Wire::Qubit(_));
            trial.outputs = trial.inputs.iter().filter(qubits).copied().collect();
        }
        Ok(self.trial_output(&value, &function.return_type, trial, func))
    }

    /// Create the qubits and bits for one parameter.
    fn trial_input(
        &mut self,
        ty: &Type,
        name: &str,
        digits: &mut Option<impl Iterator<Item = u8>>,
        trial: &mut Trial,
        func: &mut QirFunction,
    ) -> Val {
        let mut list = |builder: &mut Self, types: &mut dyn Iterator<Item = Type>| -> Vec<Val> {
            types
                .map(|ty| builder.trial_input(&ty, name, digits, trial, func))
                .collect()
        };
        match self.types.resolve_type(ty) {
            Ok(Type::Qreg(size)) => {
                Val::Array(list(self, &mut std::iter::repeat_n(Type::Qubit, size)))
            }
            Ok(Type::Array(inner, size)) => {
                Val::Array(list(self, &mut std::iter::repeat_n(*inner, size)))
            }
            Ok(Type::Tuple(items)) => Val::Tuple(list(self, &mut items.into_iter())),
            Ok(Type::Named(def)) => {
                let fields = match self.types.get_struct_def(&def) {
                    Some(def) => def.fields.clone(),
                    None => Vec::new(),
                };
                let values = list(self, &mut fields.iter().map(|f| f.ty.clone()));
                Val::Struct(fields.into_iter().map(|f| f.name).zip(values).collect())
            }
            Ok(ty @ (Type::Qubit | Type::Cbit)) => {
                let digit = digits.as_mut().map(|d| d.next() == Some(1));
                let qubit = self.alloc_qubit(digit == Some(true), func);
                let reference = digit.is_none().then(|| {
                    let reference = self.alloc_qubit(false, func);
                    func.qubit_names
                        .insert(reference, format!("the reference of {}", name));
                    self.trial_gate(QirGate::H, &[reference], func);
                    self.trial_gate(QirGate::CNOT, &[reference, qubit], func);
                    reference
                });
                if ty == Type::Qubit {
                    trial.references.extend(reference.map(|q| Wire::Qubit(q.0)));
                    trial.inputs.push(Wire::Qubit(qubit.0));
                    return Val::Qubit(qubit);
                }
                if let Some(reference) = reference {
                    let bit = self.alloc_cbit(func);
                    self.emit_measure(reference, bit, func);
                    trial.references.push(Wire::Bit(bit.0));
                }
                let bit = self.trial_bit(qubit, func);
                trial.inputs.push(Wire::Bit(bit.0));
                Val::Cbit(bit)
            }
            _ => Val::Runtime,
        }
    }

    /// Record the parts of the returned `value`.
    fn trial_output(
        &mut self,
        value: &Val,
        ty: &Type,
        trial: &mut Trial,
        func: &mut QirFunction,
    ) -> Result<(), String> {
        let types: Vec<Type> = match self.types.resolve_type(ty) {
            Ok(Type::Unit) => return Ok(()),
            Ok(Type::Qubit | Type::Cbit) => Vec::new(),
            Ok(Type::Qreg(size)) => vec![Type::Qubit; size],
            Ok(Type::Array(inner, size)) => vec![*inner; size],
            Ok(Type::Tuple(items)) => items,
            Ok(Type::Named(def)) => {
                let fields = match self.types.get_struct_def(&def) {
                    Some(def) => def.fields.clone(),
                    None => Vec::new(),
                };
                // The value has its fields in the order in which they were written.
                for field in fields {
                    let part = member(value, &field.name).unwrap_or(Val::Runtime);
                    self.trial_output(&part, &field.ty, trial, func)?;
                }
                return Ok(());
            }
            _ => {
                let known = !matches!(value, Val::Runtime | Val::Test(..));
                trial.values.push(known.then(|| text(value)));
                return Ok(());
            }
        };
        match value {
            Val::Qubit(qubit) => trial.outputs.push(Wire::Qubit(qubit.0)),
            Val::Cbit(bit) => trial.outputs.push(Wire::Bit(bit.0)),
            // `return 1;` in a function that returns a cbit.
            Val::Int(digit @ (0 | 1)) => {
                let qubit = self.alloc_qubit(*digit == 1, func);
                let bit = self.trial_bit(qubit, func);
                trial.outputs.push(Wire::Bit(bit.0));
            }
            Val::Array(items) | Val::Tuple(items) if items.len() == types.len() => {
                for (item, ty) in items.iter().zip(&types) {
                    self.trial_output(item, ty, trial, func)?;
                }
            }
            _ => {
                return Err(
                    "which classical bit the function returns depends on a measurement result"
                        .to_string(),
                )
            }
        }
        Ok(())
    }

    fn trial_bit(&mut self, qubit: QubitId, func: &mut QirFunction) -> CbitId {
        let bit = self.alloc_cbit(func);
        self.emit_measure(qubit, bit, func);
        bit
    }

    fn trial_gate(&mut self, gate: QirGate, qubits: &[QubitId], func: &mut QirFunction) {
        let args = qubits.iter().map(|q| QirValue::Qubit(*q)).collect();
        self.emit(
            func,
            QirOp::ApplyGate {
                gate,
                args,
                result: None,
            },
        );
    }
}

fn text(value: &Val) -> String {
    match value {
        Val::Int(i) => i.to_string(),
        Val::Float(f) => format!("{:?}", f),
        Val::Bool(b) => b.to_string(),
        Val::Str(s) => format!("{:?}", s),
        other => describe(other).to_string(),
    }
}
