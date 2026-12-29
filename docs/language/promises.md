# Promises: `given` and `expect`

A function can say what it does. The compiler simulates the function on **every build**, and the build fails if it does something else.

```rust
fn bell(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 00: 50%, 11: 50%
{
    H(a);
    CNOT(a, b);
    return (a, b);
}
```

A promise stands between the header and the body. A function can have several. It is checked even if nothing calls the function, and it never changes the generated OpenQASM.

If the `CNOT` is missing, `qclang check` and `qclang compile` print this and exit with status `1`:

```text
error[promise]: 'bell' does not do what it promises
 --> bell.qc:2:5
  |
2 |     given 00 expect 00: 50%, 11: 50%
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    00
  = expected: 00: 50%, 11: 50%
  = actual:   00: 50%, 10: 50%
  = hint:     look for a missing, extra or swapped gate in the function, or correct the promise
```

Complete programs with promises are in [`tests/stage2/`](../../tests/stage2/README.md): a Bell pair, teleportation and Deutsch-Jozsa.

## At a glance

| Write | Meaning |
|---|---|
| `given 00 expect 00: 50%, 11: 50%` | how likely each result is |
| `given 00 expect \|00> + \|11>` | the exact state |
| `expect same as other_fn` | does the same as another function, for every input |
| `given any expect same as input` | gives back what went in, for every input |
| `given 1 expect exactly -\|1>` | the global phase counts too |
| `given 0, angle = 0.5 expect ...` | with a value for a classical parameter |

## The input

`given` has one digit for each qubit and `cbit` of the parameters, from left to right. Registers, arrays, tuples and structs count with all their elements. `given |01>` is the same as `given 01`.

`given any` stands for every input at once, including superpositions and qubits that are entangled with something else.

Numbers, bools and strings get their value by name: `given 0, angle = 3.14159 / 2, steps = 3 expect ...`.

A promise without `given` is an error, because the same function does different things to different inputs. There are two exceptions: a function without inputs, and `same as`, which then means every input.

## The result

The digits after `expect` are the qubits and `cbit`s that the function returns, from left to right.

If it returns none, they are its qubit parameters, as the function leaves them. `-> type` can be left out for a function that returns nothing:

```rust
fn bell(a: qubit, b: qubit)
    given 00 expect 00: 50%, 11: 50%
{
    H(a);
    CNOT(a, b);
}
```

If the function has [`inout` parameters](affine-ownership.md#10-inout-qubits-come-back), they are the first digits of the result, in their order. The returned value comes after them:

```rust
// Are the two qubits different? Both stay with the caller.
fn parity(inout a: qubit, inout b: qubit) -> cbit
    given 01 expect 011: 100%        // a, b, and the returned bit
    given 11 expect 110: 100%
{
    qubit helper = |0>;
    CNOT(a, helper);
    CNOT(b, helper);
    return measure(helper);
}
```

| Function | Digits of the result |
|---|---|
| `fn f(inout a: qubit, inout b: qubit)` | `a`, `b` |
| `fn f(inout a: qubit, inout b: qubit) -> cbit` | `a`, `b`, the returned bit |
| `fn f(inout a: qubit, b: qubit) -> cbit` | `a`, the returned bit. `b` is used up |
| `fn f(inout a: qubit) -> qubit` | `a`, the returned qubit |
| `fn f(a: qubit, b: qubit) -> cbit` | the returned bit |
| `fn f(a: qubit, b: qubit)` | `a`, `b` |

The percentages of `parity` do not show phases. `given any expect same as ...` with a second version of the function does, also next to a returned bit. `same as` compares digits, so a function with `inout` can be compared with one that returns its qubits.

## Percentages

```rust
fn coin() -> cbit
    expect 0: 50%, 1: 50%
{
    qubit q = |0>;
    H(q);
    return measure(q);
}
```

* Results that are not listed must never occur, so the percentages have to add up to 100%.
* Whole percentages are exact. With decimals, `33.3%` stands for anything that rounds to it.
* Qubits are read as if they were measured at the end. Results are added up over all measurements inside the function.
* Percentages do not see phases: `|0> + |1>` and `|0> - |1>` are both `0: 50%, 1: 50%`. Use a state for that.

## Exact states

```rust
fn bell(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect |00> + |11>
    given 10 expect |00> - |11>
{
    H(a);
    CNOT(a, b);
    return (a, b);
}
```

* Whole numbers only say how the terms compare, so `|00> + |11>` needs no `1/sqrt(2)`, and `3|0> + 4|1>` means `0.6|0> + 0.8|1>`.
* Decimals are the amplitudes themselves, and their squares have to add up to 1. `0.5|00> + 0.5|11>` is an error, because an amplitude is the square root of a probability. Rounded decimals such as `0.7071|0> + 0.7071|1>` are accepted, and the result may then differ by as much as the rounding.
* `i` is the imaginary unit: `|0> + i|1>`, `0.6|0> - 0.8i|1>`, `(0.5 + 0.5i)|0> + 0.7071|1>`.
* The [global phase](#the-global-phase) is ignored.
* If the function measures something, the state has to come out for every measurement result.

If the state is wrong for some measurement results only, the error says for which:

```text
error[promise]: 'teleport' does not do what it promises
 --> teleport.qc:2:5
  |
2 |     given 1 expect |1>
  |     ^^^^^^^^^^^^^^^^^^
  |
  = given:    1
  = expected: |1>
  = actual:   |0>
  = when:     the measurements give 01 or 11 (50% of the time)
  = hint:     look for a missing, extra or swapped gate in the function, or correct the promise
```

A function that returns `cbit`s has no state. Use percentages or `same as`.

## The same as another function

```rust
fn flip_phase(q: qubit) -> qubit
    expect same as just_z
{
    H(q);
    X(q);
    H(q);
    return q;
}

fn just_z(q: qubit) -> qubit {
    Z(q);
    return q;
}
```

Without `given` this covers every input. Both functions have to take and return the same number of qubits, bits and values. Values for classical parameters are passed to both, in order.

Measurements inside the functions may differ, as long as nothing in the result shows it. If the functions differ, the error names an input for which they do:

```text
error[promise]: 'flip_phase' does not do what it promises
 --> flip_phase.qc:2:5
  |
2 |     expect same as just_z
  |     ^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    |0> + |1>
  = expected: |0> - |1>
  = actual:   |0> + |1>
  = hint:     the percentages are right, but not the phases between the terms
```

## Every input: `given any`

`same as input` promises that a function gives back what went in. This is what teleportation does:

```rust
fn teleport(msg: qubit) -> qubit
    given any expect same as input
{
    qubit alice = |0>;
    qubit bob = |0>;
    H(alice);
    CNOT(alice, bob);

    CNOT(msg, alice);
    H(msg);
    cbit m1 = measure(msg);
    cbit m2 = measure(alice);
    if (m2 == 1) { X(bob); }
    if (m1 == 1) { Z(bob); }
    return bob;
}
```

Trying `0` and `1` is not enough. Without the `Z`, this function still delivers both of them, but not `|0> + |1>`:

```text
error[promise]: 'teleport' does not do what it promises
 --> teleport.qc:2:5
  |
2 |     given any expect same as input
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    |0> + |1>
  = expected: |0> + |1>
  = actual:   |0> + |1> (50%) or |0> - |1> (50%)
  = hint:     the percentages are right, but the qubits end in a random mix of states. Look for a missing correction after a measurement, or for a helper qubit that is still entangled with them
```

One check is enough for all inputs. The compiler prepares each input qubit as half of a Bell pair and keeps the other half. The state of all pairs together afterwards describes the function completely (it is known as the Choi state).

`given any expect |0>` is possible too, for a function that gives the same state for every input. Percentages are not, because they depend on the input.

## The global phase

`|1>` and `-|1>` cannot be told apart by any measurement, so promises treat them as the same. The difference becomes visible when a function is used inside a controlled gate. For such a function, add `exactly`:

```rust
fn turn(q: qubit) -> qubit
    given 1 expect |1>
    given 1 expect exactly -|1>
{
    Z(q);
    return q;
}
```

`exactly` works with states and with `same as`, for example `expect exactly same as other_fn` and `given any expect exactly same as input`. It also checks what a controlled gate needs in addition: the function does not measure, returns every qubit that it takes, and leaves its helper qubits as they started.

`RZ(3.141592653589793, q)` is `same as` `Z(q)`, but not `exactly same as` it.

A promise for one input looks at that input only. If some inputs get an extra phase and others do not, the difference is visible even without a controlled gate. Leaving out `exactly` then hides a real mistake.

## When a promise is too large

The simulation holds up to 2^20 amplitudes, which is 20 qubits at the same time, and stops after 2^30 changes to them. `given any` and `same as` need twice the number of input qubits, so they reach up to 10.

A larger promise is **not checked**. The build goes on, with a warning, and the summary counts it separately:

```text
warning[promise]: the promise of 'large' was not checked: too large to simulate exactly: 21 qubits in 1 branch need 2097152 amplitudes (limit 1048576)
 --> large.qc:2:5
  |
2 |     given 000000000000000000000 expect |000000000000000000000>
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = hint: give the function a smaller size, such as a shorter register, or split it up

    Finished 1 file in 0.02s, 1 promise not checked
```

There are three ways to get a check anyway: name one input instead of `given any`, promise something about a smaller function that the large one uses, or write the function for a smaller register.

The same warning appears in two rare cases: if a function returns one of several bits depending on a measurement, and if functions compared with `same as` return a number or bool that depends on a measurement.

### In CI

A warning is easy to miss there. With `--fail-on-unchecked`, the exit status is `1` if any promise was not checked:

```bash
qclang check --fail-on-unchecked *.qc
```

`qclang test --fail-on-unchecked` does the same for the programs in a directory.

The flag is newer than version 0.3.0, which `pip install qclang` installs. With that version, use this command. It also fails if a program does not compile or a promise is broken:

```bash
qclang compile *.qc -f json -o qc-json && python3 -c "import json,pathlib,sys; sys.exit(any(json.loads(f.read_text('utf-8'))['promises']['unchecked'] for f in pathlib.Path('qc-json').rglob('*.json')))"
```

In version 0.3.0, every file needs its own name, because all results go into one directory, and a second one with the same name replaces the first. The next release [keeps the directories](../cli/commands.md#several-files-in-one-directory). Run the command as a step of its own, so that a later command cannot hide its exit status.

## Rules

* `main` cannot have a promise, because it returns no qubits or bits. Move the circuit into a function.
* A parameter that holds both qubits and numbers, such as a struct with a `qubit` and an `int`, cannot get an input.
* `given`, `expect`, `any`, `same`, `as`, `input` and `exactly` are only special inside a promise. They can still be used as names. If there is a function called `input`, `same as input` is an error, because it could mean either.
* Digits are read as a number first, and 20 digits that start with 1 are out of range. Use the ket form for them: `given |1010...>`.
* Promises are checked before `-O`, which removes gates on qubits that are never measured.
