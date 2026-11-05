"""TEST STAND-IN for the integer-model package (no GPU): always answers "0" then <|eot|>.

Lets sworn_prover.py run on a PC so the service, spool and agent plumbing can be tested end to end.
"0" is token 28 in Llama 4's vocabulary, an allowed answer in every devnet vault template.
"""

ZERO, EOT = 28, 200008


class _Model:
    def new_sequence(self):
        return []

    def extend(self, seq, tokens):
        seq.extend(tokens)
        # One prediction per input token; only the last matters to the caller.
        nxt = EOT if seq and seq[-1] == ZERO else ZERO
        return [ZERO] * (len(tokens) - 1) + [nxt]

    def free(self, seq):
        seq.clear()


def load_from_folder(folder, device):
    return _Model()
