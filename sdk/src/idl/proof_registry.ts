// Generated from the program IDL. Do not edit.
export default {
  "address": "2K6xEPgBmr9BpRHv1LPLZszDupHnytNzWqB7QKUBeBR4",
  "metadata": {
    "name": "proof_registry",
    "version": "0.1.0",
    "spec": "0.1.0",
    "description": "Layer 1: model registry, prover bonds, jobs, attestations, challenges and committee votes for FlashProve-proven inference"
  },
  "instructions": [
    {
      "name": "add_bond",
      "discriminator": [
        67,
        104,
        1,
        227,
        44,
        237,
        39,
        95
      ],
      "accounts": [
        {
          "name": "authority",
          "writable": true,
          "signer": true,
          "relations": [
            "prover"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "prover",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  112,
                  114,
                  111,
                  118,
                  101,
                  114
                ]
              },
              {
                "kind": "account",
                "path": "authority"
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": [
        {
          "name": "amount",
          "type": "u64"
        }
      ]
    },
    {
      "name": "attest",
      "docs": [
        "A bonded prover attests a reply. The program builds the 4,104-byte request file",
        "(prompt ‖ reply ‖ fill, r, e) and stores its sha256: the proof must verify against exactly it."
      ],
      "discriminator": [
        83,
        148,
        120,
        119,
        144,
        139,
        117,
        160
      ],
      "accounts": [
        {
          "name": "authority",
          "signer": true,
          "relations": [
            "prover"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "prover",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  112,
                  114,
                  111,
                  118,
                  101,
                  114
                ]
              },
              {
                "kind": "account",
                "path": "authority"
              }
            ]
          }
        },
        {
          "name": "model"
        },
        {
          "name": "job",
          "writable": true
        }
      ],
      "args": [
        {
          "name": "reply",
          "type": {
            "vec": "u32"
          }
        },
        {
          "name": "proof_sha256",
          "type": {
            "array": [
              "u8",
              32
            ]
          }
        },
        {
          "name": "proof_uri",
          "type": {
            "array": [
              "u8",
              64
            ]
          }
        }
      ]
    },
    {
      "name": "challenge",
      "docs": [
        "Challenge an attestation inside its window, posting `challenge_bond` lamports."
      ],
      "discriminator": [
        16,
        107,
        14,
        39,
        244,
        150,
        81,
        187
      ],
      "accounts": [
        {
          "name": "challenger",
          "writable": true,
          "signer": true
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "job",
          "writable": true
        },
        {
          "name": "challenge",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  104,
                  97,
                  108,
                  108,
                  101,
                  110,
                  103,
                  101
                ]
              },
              {
                "kind": "account",
                "path": "job"
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": []
    },
    {
      "name": "close_job",
      "docs": [
        "Close a finished job (final, rejected, expired or voided; its fee already paid out) and",
        "return its rent to whoever paid for it. Only the requester can close: it decides when it no",
        "longer needs the record, so nobody else can delete a result before the requester has read it.",
        "The job's events stay in the transaction history."
      ],
      "discriminator": [
        90,
        100,
        180,
        200,
        200,
        163,
        120,
        182
      ],
      "accounts": [
        {
          "name": "requester",
          "signer": true
        },
        {
          "name": "job",
          "writable": true
        },
        {
          "name": "rent_to",
          "writable": true
        }
      ],
      "args": []
    },
    {
      "name": "expire",
      "docs": [
        "No attestation by the deadline: the fee goes back. TODO: penalise an assigned prover."
      ],
      "discriminator": [
        243,
        83,
        205,
        58,
        57,
        201,
        247,
        146
      ],
      "accounts": [
        {
          "name": "job",
          "writable": true
        },
        {
          "name": "fee_payer",
          "writable": true
        }
      ],
      "args": []
    },
    {
      "name": "finalize",
      "docs": [
        "After an unchallenged window, the attestation is final and the prover is paid."
      ],
      "discriminator": [
        171,
        61,
        218,
        56,
        127,
        115,
        12,
        217
      ],
      "accounts": [
        {
          "name": "job",
          "writable": true
        },
        {
          "name": "prover",
          "writable": true
        },
        {
          "name": "prover_authority",
          "writable": true
        }
      ],
      "args": []
    },
    {
      "name": "init_config",
      "discriminator": [
        23,
        235,
        115,
        232,
        168,
        96,
        1,
        231
      ],
      "accounts": [
        {
          "name": "admin",
          "writable": true,
          "signer": true
        },
        {
          "name": "config",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": [
        {
          "name": "p",
          "type": {
            "defined": {
              "name": "ConfigParams"
            }
          }
        }
      ]
    },
    {
      "name": "post_job",
      "docs": [
        "Post a job. `requester` signs (a wallet, or a program PDA through CPI) and owns the result.",
        "`assigned_prover` = default means any bonded prover may attest. `fee_lamports` is escrowed",
        "in the job from `payer`: paid to the prover when the job is final, refunded to `payer` when",
        "it is rejected, expired or voided."
      ],
      "discriminator": [
        34,
        208,
        58,
        248,
        129,
        234,
        179,
        211
      ],
      "accounts": [
        {
          "name": "payer",
          "writable": true,
          "signer": true
        },
        {
          "name": "requester",
          "signer": true
        },
        {
          "name": "model"
        },
        {
          "name": "job",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  106,
                  111,
                  98
                ]
              },
              {
                "kind": "account",
                "path": "requester"
              },
              {
                "kind": "arg",
                "path": "job_id"
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": [
        {
          "name": "job_id",
          "type": "u64"
        },
        {
          "name": "prompt",
          "type": {
            "vec": "u32"
          }
        },
        {
          "name": "max_reply",
          "type": "u16"
        },
        {
          "name": "attest_secs",
          "type": "u32"
        },
        {
          "name": "assigned_prover",
          "type": "pubkey"
        },
        {
          "name": "fee_lamports",
          "type": "u64"
        }
      ]
    },
    {
      "name": "register_model",
      "docs": [
        "Register a committed model. Write-once. For a public-weights commitment anyone can rebuild",
        "`commitment_id` from the weights and the published seed (FlashProve examples/maverick)."
      ],
      "discriminator": [
        111,
        236,
        93,
        31,
        195,
        210,
        142,
        125
      ],
      "accounts": [
        {
          "name": "admin",
          "writable": true,
          "signer": true,
          "relations": [
            "config"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "model",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  109,
                  111,
                  100,
                  101,
                  108
                ]
              },
              {
                "kind": "arg",
                "path": "a.commitment_id"
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": [
        {
          "name": "a",
          "type": {
            "defined": {
              "name": "ModelArgs"
            }
          }
        }
      ]
    },
    {
      "name": "register_prover",
      "discriminator": [
        170,
        190,
        182,
        150,
        76,
        46,
        227,
        208
      ],
      "accounts": [
        {
          "name": "authority",
          "writable": true,
          "signer": true
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "prover",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  112,
                  114,
                  111,
                  118,
                  101,
                  114
                ]
              },
              {
                "kind": "account",
                "path": "authority"
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": [
        {
          "name": "bond",
          "type": "u64"
        }
      ]
    },
    {
      "name": "request_unbond",
      "docs": [
        "Start unbonding. The prover can't attest while unbonding."
      ],
      "discriminator": [
        11,
        35,
        179,
        103,
        226,
        159,
        251,
        63
      ],
      "accounts": [
        {
          "name": "authority",
          "writable": true,
          "signer": true,
          "relations": [
            "prover"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "prover",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  112,
                  114,
                  111,
                  118,
                  101,
                  114
                ]
              },
              {
                "kind": "account",
                "path": "authority"
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": []
    },
    {
      "name": "set_committee",
      "docs": [
        "MVP: admin-set committee. TODO: timelock + staked, slashable verifiers."
      ],
      "discriminator": [
        197,
        116,
        137,
        105,
        6,
        92,
        129,
        215
      ],
      "accounts": [
        {
          "name": "admin",
          "signer": true,
          "relations": [
            "config"
          ]
        },
        {
          "name": "config",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        }
      ],
      "args": [
        {
          "name": "members",
          "type": {
            "vec": "pubkey"
          }
        },
        {
          "name": "threshold",
          "type": "u8"
        }
      ]
    },
    {
      "name": "set_model_active",
      "discriminator": [
        142,
        175,
        60,
        93,
        248,
        15,
        67,
        121
      ],
      "accounts": [
        {
          "name": "admin",
          "signer": true,
          "relations": [
            "config"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "model",
          "writable": true
        }
      ],
      "args": [
        {
          "name": "active",
          "type": "bool"
        }
      ]
    },
    {
      "name": "timeout_challenge",
      "docs": [
        "The committee didn't reach a verdict within `dispute_secs` of the challenge. Nobody is",
        "slashed: the challenger's bond and the fee are refunded, the prover's job is released, and",
        "the job is VOIDED (a vault treats it as HOLD). Permissionless."
      ],
      "discriminator": [
        15,
        101,
        245,
        99,
        220,
        185,
        252,
        152
      ],
      "accounts": [
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "job",
          "writable": true
        },
        {
          "name": "challenge",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  104,
                  97,
                  108,
                  108,
                  101,
                  110,
                  103,
                  101
                ]
              },
              {
                "kind": "account",
                "path": "job"
              }
            ]
          }
        },
        {
          "name": "prover",
          "writable": true
        },
        {
          "name": "challenger",
          "writable": true
        },
        {
          "name": "fee_payer",
          "writable": true
        }
      ],
      "args": []
    },
    {
      "name": "vote",
      "docs": [
        "A committee member votes on a challenged attestation after running `cp_verify`.",
        "`valid` = the proof at `proof_uri` hashes to `proof_sha256` and `cp_verify` accepts it against",
        "`request_hash`'s file, the model's commitment ID and pinned config (see docs)."
      ],
      "discriminator": [
        227,
        110,
        155,
        23,
        136,
        126,
        172,
        25
      ],
      "accounts": [
        {
          "name": "member",
          "signer": true
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "job",
          "writable": true
        },
        {
          "name": "challenge",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  104,
                  97,
                  108,
                  108,
                  101,
                  110,
                  103,
                  101
                ]
              },
              {
                "kind": "account",
                "path": "job"
              }
            ]
          }
        },
        {
          "name": "prover",
          "writable": true
        },
        {
          "name": "challenger",
          "writable": true
        },
        {
          "name": "prover_authority",
          "writable": true
        },
        {
          "name": "fee_payer",
          "writable": true
        }
      ],
      "args": [
        {
          "name": "valid",
          "type": "bool"
        }
      ]
    },
    {
      "name": "withdraw_bond",
      "discriminator": [
        222,
        199,
        141,
        31,
        188,
        93,
        155,
        40
      ],
      "accounts": [
        {
          "name": "authority",
          "writable": true,
          "signer": true,
          "relations": [
            "prover"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  99,
                  111,
                  110,
                  102,
                  105,
                  103
                ]
              }
            ]
          }
        },
        {
          "name": "prover",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  112,
                  114,
                  111,
                  118,
                  101,
                  114
                ]
              },
              {
                "kind": "account",
                "path": "authority"
              }
            ]
          }
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": []
    }
  ],
  "accounts": [
    {
      "name": "Challenge",
      "discriminator": [
        119,
        250,
        161,
        121,
        119,
        81,
        22,
        208
      ]
    },
    {
      "name": "Config",
      "discriminator": [
        155,
        12,
        170,
        224,
        30,
        250,
        204,
        130
      ]
    },
    {
      "name": "Job",
      "discriminator": [
        75,
        124,
        80,
        203,
        161,
        180,
        202,
        80
      ]
    },
    {
      "name": "Model",
      "discriminator": [
        152,
        221,
        247,
        122,
        185,
        125,
        223,
        151
      ]
    },
    {
      "name": "Prover",
      "discriminator": [
        197,
        180,
        35,
        52,
        200,
        187,
        38,
        204
      ]
    }
  ],
  "events": [
    {
      "name": "Attested",
      "discriminator": [
        184,
        102,
        113,
        199,
        220,
        197,
        96,
        50
      ]
    },
    {
      "name": "Challenged",
      "discriminator": [
        208,
        48,
        104,
        229,
        231,
        85,
        175,
        193
      ]
    },
    {
      "name": "DisputeTimedOut",
      "discriminator": [
        137,
        64,
        237,
        240,
        254,
        236,
        189,
        185
      ]
    },
    {
      "name": "JobClosed",
      "discriminator": [
        123,
        63,
        243,
        153,
        174,
        212,
        2,
        55
      ]
    },
    {
      "name": "JobPosted",
      "discriminator": [
        18,
        171,
        12,
        141,
        212,
        169,
        183,
        52
      ]
    },
    {
      "name": "Resolved",
      "discriminator": [
        148,
        46,
        187,
        66,
        35,
        1,
        255,
        147
      ]
    }
  ],
  "errors": [
    {
      "code": 6000,
      "name": "BadParams",
      "msg": "bad config params"
    },
    {
      "code": 6001,
      "name": "BadCommittee",
      "msg": "committee size or threshold invalid"
    },
    {
      "code": 6002,
      "name": "UnsupportedWindow",
      "msg": "only a 1,024-token window is supported"
    },
    {
      "code": 6003,
      "name": "UnsupportedPolicy",
      "msg": "only the exact-match policy is supported"
    },
    {
      "code": 6004,
      "name": "NoEndToken",
      "msg": "model needs at least one end token"
    },
    {
      "code": 6005,
      "name": "ModelInactive",
      "msg": "model is not active"
    },
    {
      "code": 6006,
      "name": "BondTooSmall",
      "msg": "bond below minimum"
    },
    {
      "code": 6007,
      "name": "Unbonding",
      "msg": "prover is unbonding"
    },
    {
      "code": 6008,
      "name": "StillBonded",
      "msg": "bond still locked"
    },
    {
      "code": 6009,
      "name": "OpenJobs",
      "msg": "prover has open jobs"
    },
    {
      "code": 6010,
      "name": "BadPrompt",
      "msg": "prompt empty or too long for the window"
    },
    {
      "code": 6011,
      "name": "BadReplyLimit",
      "msg": "reply length out of range"
    },
    {
      "code": 6012,
      "name": "BadReply",
      "msg": "reply must end with exactly one end token"
    },
    {
      "code": 6013,
      "name": "WrongStatus",
      "msg": "job is not in the right status"
    },
    {
      "code": 6014,
      "name": "TooLate",
      "msg": "too late"
    },
    {
      "code": 6015,
      "name": "TooEarly",
      "msg": "too early"
    },
    {
      "code": 6016,
      "name": "NotAssigned",
      "msg": "job is assigned to another prover"
    },
    {
      "code": 6017,
      "name": "WrongModel",
      "msg": "model does not match the job"
    },
    {
      "code": 6018,
      "name": "WrongProver",
      "msg": "prover does not match the job"
    },
    {
      "code": 6019,
      "name": "WrongChallenger",
      "msg": "challenger does not match"
    },
    {
      "code": 6020,
      "name": "NotCommittee",
      "msg": "signer is not on the committee"
    },
    {
      "code": 6021,
      "name": "AlreadyVoted",
      "msg": "member already voted"
    },
    {
      "code": 6022,
      "name": "Overflow",
      "msg": "arithmetic overflow"
    },
    {
      "code": 6023,
      "name": "WrongPayee",
      "msg": "payout account does not match the job"
    },
    {
      "code": 6024,
      "name": "WrongRequester",
      "msg": "signer is not the job's requester"
    }
  ],
  "types": [
    {
      "name": "Attested",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "prover",
            "type": "pubkey"
          },
          {
            "name": "request_hash",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "proof_sha256",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          }
        ]
      }
    },
    {
      "name": "Challenge",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "challenger",
            "type": "pubkey"
          },
          {
            "name": "bond",
            "type": "u64"
          },
          {
            "name": "opened_ts",
            "type": "i64"
          },
          {
            "name": "votes_valid",
            "type": "u8"
          },
          {
            "name": "votes_invalid",
            "type": "u8"
          },
          {
            "name": "voted",
            "type": "u8"
          },
          {
            "name": "resolved",
            "type": "bool"
          },
          {
            "name": "bump",
            "type": "u8"
          }
        ]
      }
    },
    {
      "name": "Challenged",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "challenger",
            "type": "pubkey"
          }
        ]
      }
    },
    {
      "name": "Config",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "admin",
            "type": "pubkey"
          },
          {
            "name": "committee",
            "type": {
              "array": [
                "pubkey",
                5
              ]
            }
          },
          {
            "name": "committee_len",
            "type": "u8"
          },
          {
            "name": "threshold",
            "type": "u8"
          },
          {
            "name": "challenge_secs",
            "type": "u32"
          },
          {
            "name": "unbond_secs",
            "type": "u32"
          },
          {
            "name": "dispute_secs",
            "docs": [
              "How long the committee has to settle a challenge before anyone can void it."
            ],
            "type": "u32"
          },
          {
            "name": "min_bond",
            "type": "u64"
          },
          {
            "name": "challenge_bond",
            "type": "u64"
          },
          {
            "name": "slash_bps",
            "type": "u16"
          },
          {
            "name": "bump",
            "type": "u8"
          }
        ]
      }
    },
    {
      "name": "ConfigParams",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "challenge_secs",
            "type": "u32"
          },
          {
            "name": "unbond_secs",
            "type": "u32"
          },
          {
            "name": "dispute_secs",
            "type": "u32"
          },
          {
            "name": "min_bond",
            "type": "u64"
          },
          {
            "name": "challenge_bond",
            "type": "u64"
          },
          {
            "name": "slash_bps",
            "type": "u16"
          }
        ]
      }
    },
    {
      "name": "DisputeTimedOut",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "job",
            "type": "pubkey"
          }
        ]
      }
    },
    {
      "name": "Job",
      "serialization": "bytemuck",
      "repr": {
        "kind": "c"
      },
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "requester",
            "type": "pubkey"
          },
          {
            "name": "model",
            "type": "pubkey"
          },
          {
            "name": "prover",
            "docs": [
              "Prover authority that attested."
            ],
            "type": "pubkey"
          },
          {
            "name": "assigned_prover",
            "type": "pubkey"
          },
          {
            "name": "fee_payer",
            "docs": [
              "Who escrowed the fee, and gets it back if the job doesn't finish."
            ],
            "type": "pubkey"
          },
          {
            "name": "request_hash",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "proof_sha256",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "proof_uri",
            "type": {
              "array": [
                "u8",
                64
              ]
            }
          },
          {
            "name": "job_id",
            "type": "u64"
          },
          {
            "name": "fee_lamports",
            "docs": [
              "Escrowed in this account's lamports until released."
            ],
            "type": "u64"
          },
          {
            "name": "created_ts",
            "type": "i64"
          },
          {
            "name": "attest_deadline",
            "type": "i64"
          },
          {
            "name": "attested_ts",
            "type": "i64"
          },
          {
            "name": "challenge_end",
            "type": "i64"
          },
          {
            "name": "prompt_len",
            "type": "u16"
          },
          {
            "name": "max_reply",
            "type": "u16"
          },
          {
            "name": "reply_len",
            "type": "u16"
          },
          {
            "name": "status",
            "type": "u8"
          },
          {
            "name": "bump",
            "type": "u8"
          },
          {
            "name": "reply",
            "type": {
              "array": [
                "u32",
                32
              ]
            }
          },
          {
            "name": "prompt",
            "type": {
              "array": [
                "u32",
                1024
              ]
            }
          }
        ]
      }
    },
    {
      "name": "JobClosed",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "requester",
            "type": "pubkey"
          },
          {
            "name": "job_id",
            "type": "u64"
          }
        ]
      }
    },
    {
      "name": "JobPosted",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "requester",
            "type": "pubkey"
          },
          {
            "name": "model",
            "type": "pubkey"
          },
          {
            "name": "job_id",
            "type": "u64"
          },
          {
            "name": "fee_lamports",
            "type": "u64"
          }
        ]
      }
    },
    {
      "name": "Model",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "commitment_id",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "config_hash",
            "docs": [
              "sha256(policy.txt ‖ KL.bin ‖ layout.txt): the three config files verifiers must hold."
            ],
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "ivk_key_hash",
            "docs": [
              "sha256(ivk/key.bin)."
            ],
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "weights_manifest_hash",
            "docs": [
              "sha256 of the weights' checksum list (examples/maverick/weights.sha256)."
            ],
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "flashprove_version",
            "docs": [
              "FlashProve release, e.g. \"0.16.0\", zero-padded."
            ],
            "type": {
              "array": [
                "u8",
                16
              ]
            }
          },
          {
            "name": "window",
            "type": "u16"
          },
          {
            "name": "policy",
            "type": "u8"
          },
          {
            "name": "end_tokens",
            "docs": [
              "End-token ids from generation_config.json; 0 = unused slot."
            ],
            "type": {
              "array": [
                "u32",
                4
              ]
            }
          },
          {
            "name": "files_uri",
            "docs": [
              "Arweave id of a tarball of the public files (config + ivk)."
            ],
            "type": {
              "array": [
                "u8",
                64
              ]
            }
          },
          {
            "name": "active",
            "type": "bool"
          },
          {
            "name": "registered_by",
            "type": "pubkey"
          },
          {
            "name": "bump",
            "type": "u8"
          }
        ]
      }
    },
    {
      "name": "ModelArgs",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "commitment_id",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "config_hash",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "ivk_key_hash",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "weights_manifest_hash",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "flashprove_version",
            "type": {
              "array": [
                "u8",
                16
              ]
            }
          },
          {
            "name": "window",
            "type": "u16"
          },
          {
            "name": "policy",
            "type": "u8"
          },
          {
            "name": "end_tokens",
            "type": {
              "array": [
                "u32",
                4
              ]
            }
          },
          {
            "name": "files_uri",
            "type": {
              "array": [
                "u8",
                64
              ]
            }
          }
        ]
      }
    },
    {
      "name": "Prover",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "authority",
            "type": "pubkey"
          },
          {
            "name": "bond",
            "type": "u64"
          },
          {
            "name": "open_jobs",
            "type": "u32"
          },
          {
            "name": "unbond_at",
            "type": "i64"
          },
          {
            "name": "jobs_done",
            "type": "u64"
          },
          {
            "name": "slashed_total",
            "type": "u64"
          },
          {
            "name": "bump",
            "type": "u8"
          }
        ]
      }
    },
    {
      "name": "Resolved",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "valid",
            "type": "bool"
          }
        ]
      }
    }
  ]
} as const;
