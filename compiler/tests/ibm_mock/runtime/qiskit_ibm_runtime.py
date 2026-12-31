"""A stand-in for IBM's `qiskit-ibm-runtime`, so that the tests of `--provider ibm` never contact IBM.

MOCK_IBM says what happens. MOCK_IBM_CALLS is a file that gets one line of JSON for each call. The texts
of the errors are those of qiskit-ibm-runtime 0.53.0, except for the network errors.
"""
import json
import logging
import os

__version__ = "0.0.mock"

SCENARIO = os.environ.get("MOCK_IBM", "done")
OTHER_INSTANCE = "crn:v1:bluemix:public:quantum-computing:eu-de:a/0123456789abcdef:other-instance::"

logger = logging.getLogger(__name__)
logger.addHandler(logging.StreamHandler())


def record(call, **arguments):
    with open(os.environ["MOCK_IBM_CALLS"], "a", encoding="utf-8") as calls:
        calls.write(json.dumps(dict(arguments, call=call)) + "\n")


class Backend:
    name = "ibm_mock"
    num_qubits = 5


class Bits:
    def join_data(self):
        return self

    def get_counts(self):
        return {"00": 30, "11": 20}


class Job:
    def job_id(self):
        return "mock-job-1"

    def backend(self):
        return Backend()

    def status(self):
        if SCENARIO == "offline":
            raise ConnectionError(f"no route to https://example.invalid/{OTHER_INSTANCE.replace(':', '%3A')}?limit=1")
        return {"failed": "ERROR", "no reason": "ERROR", "cancelled": "CANCELLED", "queued": "QUEUED"}.get(
            SCENARIO, "DONE"
        )

    def error_message(self):
        if SCENARIO == "failed":
            return f"Job mock-job-1 has failed:\nError code 6073; too many branches for {OTHER_INSTANCE}."
        return None

    def result(self):
        if SCENARIO == "no result":
            raise TimeoutError("the server did not answer")
        return [Bits()]


class QiskitRuntimeService:
    def __init__(self, channel=None, token=None, instance=None):
        record("service", channel=channel, token=token, instance=instance)
        if SCENARIO == "no account":
            raise RuntimeError(
                "Unable to find account. Please make sure an account with the channel name "
                "'ibm_quantum_platform' is saved."
            )
        if SCENARIO == "wrong instance":
            logger.warning("Invalid instance %s", instance)
            logger.warning("Request headers: {'Service-CRN': '%s', 'Authorization': 'apikey %s'}", instance, token)
            raise ValueError(
                "The given API token is associated with an account that does not have access "
                f"to the instance {instance}. To use this instance, use an API token generated "
                f"from the account with this instance available. [{token}]"
            )

    def least_busy(self, **filters):
        record("least_busy", **filters)
        return Backend()

    def job(self, job_id):
        record("job", job_id=job_id)
        return Job()


class Options:
    max_execution_time = None


class SamplerV2:
    def __init__(self, mode):
        self.mode = mode
        self.options = Options()

    def run(self, pubs, shots):
        record("run", device=self.mode.name, shots=shots, max_execution_time=self.options.max_execution_time)
        return Job()
