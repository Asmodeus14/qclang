"""Reads the lines that QCLang writes, and keeps only what the bridge looks at."""
from collections import Counter
from types import SimpleNamespace


class Circuit:
    num_qubits = 0
    num_clbits = 0

    def __init__(self):
        self.data = []

    def append(self, name, blocks=()):
        operation = SimpleNamespace(name=name, blocks=list(blocks))
        self.data.append(SimpleNamespace(operation=operation))
        return operation

    def depth(self):
        return len(self.data)

    def count_ops(self):
        return Counter(instruction.operation.name for instruction in self.data)


def size(line):
    return int(line[line.index("[") + 1 : line.index("]")])


def loads(text):
    circuit = Circuit()
    # The open blocks, each with the `if` that it belongs to.
    blocks = [(circuit, None)]
    for line in text.splitlines():
        line = line.strip()
        block, operation = blocks[-1]
        if line.startswith("if ("):
            body = Circuit()
            blocks.append((body, block.append("if_else", [body])))
        elif line == "} else {":
            body = Circuit()
            operation.blocks.append(body)
            blocks[-1] = (body, operation)
        elif line == "}":
            blocks.pop()
        elif line.startswith("qubit["):
            circuit.num_qubits += size(line)
        elif line.startswith("bit["):
            circuit.num_clbits += size(line)
        elif " = measure " in line:
            block.append("measure")
        elif line and not line.startswith(("//", "OPENQASM", "include", "gate")):
            block.append(line.split()[0].split("(")[0])
    if len(blocks) != 1:
        raise ValueError("a block is not closed")
    return circuit
