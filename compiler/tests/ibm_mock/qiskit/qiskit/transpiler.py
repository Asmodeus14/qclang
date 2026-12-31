class PassManager:
    def run(self, circuit):
        return circuit


def generate_preset_pass_manager(optimization_level, backend):
    return PassManager()
