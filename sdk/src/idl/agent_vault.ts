// Generated from the program IDL. Do not edit.
export default {
  "address": "5hMc1QehTPwbBZ8MDnS8KMr62j7MQGSYjw16nFmmkZ5u",
  "metadata": {
    "name": "agent_vault",
    "version": "0.1.0",
    "spec": "0.1.0",
    "description": "Agent vaults: an AI agent's own funds, traded only on FlashProve-proven model replies to prompts it publishes"
  },
  "instructions": [
    {
      "name": "add_mint",
      "docs": [
        "Add a token the agent may trade, as the next slot. Only before the first decision, so a",
        "reply's meaning never changes."
      ],
      "discriminator": [
        171,
        222,
        111,
        37,
        60,
        166,
        208,
        108
      ],
      "accounts": [
        {
          "name": "operator",
          "writable": true,
          "signer": true,
          "relations": [
            "agent"
          ]
        },
        {
          "name": "agent",
          "writable": true
        },
        {
          "name": "mint"
        },
        {
          "name": "hold",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  104,
                  111,
                  108,
                  100
                ]
              },
              {
                "kind": "account",
                "path": "agent"
              },
              {
                "kind": "account",
                "path": "mint"
              }
            ]
          }
        },
        {
          "name": "token_program",
          "address": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        },
        {
          "name": "rent",
          "address": "SysvarRent111111111111111111111111111111111"
        }
      ],
      "args": []
    },
    {
      "name": "close_decision",
      "docs": [
        "Close an open decision that can't execute: no final proof, or the operator let the execute",
        "window pass (then the proven reply is still recorded, as SKIPPED). Permissionless."
      ],
      "discriminator": [
        196,
        140,
        22,
        182,
        186,
        159,
        65,
        103
      ],
      "accounts": [
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  97,
                  103,
                  101,
                  110,
                  116,
                  95,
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
          "name": "agent",
          "writable": true,
          "relations": [
            "decision"
          ]
        },
        {
          "name": "decision",
          "writable": true
        },
        {
          "name": "job",
          "relations": [
            "decision"
          ]
        },
        {
          "name": "model",
          "relations": [
            "agent"
          ]
        }
      ],
      "args": []
    },
    {
      "name": "close_job",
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
          "name": "agent",
          "relations": [
            "decision"
          ]
        },
        {
          "name": "decision"
        },
        {
          "name": "job",
          "writable": true,
          "relations": [
            "decision"
          ]
        },
        {
          "name": "rent_to",
          "writable": true
        },
        {
          "name": "registry_program",
          "address": "2K6xEPgBmr9BpRHv1LPLZszDupHnytNzWqB7QKUBeBR4"
        }
      ],
      "args": []
    },
    {
      "name": "create_agent",
      "docs": [
        "Create an agent account with its allowed replies (fixed for its life) and its USDC hold."
      ],
      "discriminator": [
        143,
        66,
        198,
        95,
        110,
        85,
        83,
        249
      ],
      "accounts": [
        {
          "name": "operator",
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
                  97,
                  103,
                  101,
                  110,
                  116,
                  95,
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
          "name": "agent",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  97,
                  103,
                  101,
                  110,
                  116
                ]
              },
              {
                "kind": "account",
                "path": "operator"
              },
              {
                "kind": "arg",
                "path": "id"
              }
            ]
          }
        },
        {
          "name": "usdc_mint",
          "relations": [
            "config"
          ]
        },
        {
          "name": "usdc_hold",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  104,
                  111,
                  108,
                  100
                ]
              },
              {
                "kind": "account",
                "path": "agent"
              },
              {
                "kind": "account",
                "path": "usdc_mint"
              }
            ]
          }
        },
        {
          "name": "prompt",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  112,
                  114,
                  111,
                  109,
                  112,
                  116
                ]
              },
              {
                "kind": "account",
                "path": "agent"
              }
            ]
          }
        },
        {
          "name": "model",
          "docs": [
            "The committed model this agent decides with: any active model in the proof registry."
          ]
        },
        {
          "name": "token_program",
          "address": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        },
        {
          "name": "rent",
          "address": "SysvarRent111111111111111111111111111111111"
        }
      ],
      "args": [
        {
          "name": "id",
          "type": "u64"
        },
        {
          "name": "name",
          "type": {
            "array": [
              "u8",
              32
            ]
          }
        },
        {
          "name": "max_reply",
          "type": "u8"
        },
        {
          "name": "answers",
          "type": {
            "vec": {
              "defined": {
                "name": "AnswerArg"
              }
            }
          }
        }
      ]
    },
    {
      "name": "execute_decision",
      "docs": [
        "Do what the proven reply says. `min_out` and the swap route are the operator's (their own",
        "money); the program fixes the side, the token and the amount, and checks what moved."
      ],
      "discriminator": [
        49,
        147,
        152,
        68,
        121,
        24,
        31,
        148
      ],
      "accounts": [
        {
          "name": "operator",
          "signer": true,
          "relations": [
            "agent"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  97,
                  103,
                  101,
                  110,
                  116,
                  95,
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
          "name": "agent",
          "writable": true,
          "relations": [
            "decision"
          ]
        },
        {
          "name": "decision",
          "writable": true
        },
        {
          "name": "job",
          "relations": [
            "decision"
          ]
        },
        {
          "name": "model",
          "relations": [
            "agent"
          ]
        },
        {
          "name": "source",
          "writable": true
        },
        {
          "name": "dest",
          "writable": true
        },
        {
          "name": "swap_program",
          "address": "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4"
        },
        {
          "name": "token_program",
          "address": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
        }
      ],
      "args": [
        {
          "name": "min_out",
          "type": "u64"
        },
        {
          "name": "route_data",
          "type": "bytes"
        }
      ]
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
                  97,
                  103,
                  101,
                  110,
                  116,
                  95,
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
          "name": "model"
        },
        {
          "name": "usdc_mint"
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
      "name": "migrate_agent",
      "docs": [
        "Return a finished decision's job rent to whoever paid it. Permissionless.",
        "One-time upgrade of an agent created before agents chose their model: grows the account by",
        "the `model` field and sets it to the config's default model. Anyone may pay for it."
      ],
      "discriminator": [
        102,
        150,
        249,
        223,
        92,
        169,
        131,
        39
      ],
      "accounts": [
        {
          "name": "payer",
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
                  97,
                  103,
                  101,
                  110,
                  116,
                  95,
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
          "name": "agent",
          "writable": true
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": []
    },
    {
      "name": "request_decision",
      "docs": [
        "Post the staged prompt as a proof-registry job (the agent PDA is the requester) and open a",
        "decision. The full prompt goes into the transaction log."
      ],
      "discriminator": [
        88,
        109,
        143,
        2,
        60,
        242,
        83,
        143
      ],
      "accounts": [
        {
          "name": "operator",
          "writable": true,
          "signer": true,
          "relations": [
            "agent"
          ]
        },
        {
          "name": "config",
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  97,
                  103,
                  101,
                  110,
                  116,
                  95,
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
          "name": "agent",
          "writable": true
        },
        {
          "name": "prompt",
          "relations": [
            "agent"
          ]
        },
        {
          "name": "decision",
          "writable": true,
          "pda": {
            "seeds": [
              {
                "kind": "const",
                "value": [
                  100,
                  101,
                  99,
                  105,
                  115,
                  105,
                  111,
                  110
                ]
              },
              {
                "kind": "account",
                "path": "agent"
              },
              {
                "kind": "account",
                "path": "agent.next_decision",
                "account": "Agent"
              }
            ]
          }
        },
        {
          "name": "model",
          "relations": [
            "agent"
          ]
        },
        {
          "name": "job",
          "writable": true
        },
        {
          "name": "treasury",
          "writable": true,
          "relations": [
            "config"
          ]
        },
        {
          "name": "registry_program",
          "address": "2K6xEPgBmr9BpRHv1LPLZszDupHnytNzWqB7QKUBeBR4"
        },
        {
          "name": "system_program",
          "address": "11111111111111111111111111111111"
        }
      ],
      "args": []
    },
    {
      "name": "update_config",
      "discriminator": [
        29,
        158,
        252,
        191,
        10,
        83,
        219,
        99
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
                  97,
                  103,
                  101,
                  110,
                  116,
                  95,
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
          "name": "p",
          "type": {
            "defined": {
              "name": "ConfigParams"
            }
          }
        },
        {
          "name": "new_admin",
          "type": "pubkey"
        }
      ]
    },
    {
      "name": "withdraw",
      "docs": [
        "Operator takes funds out of one of the agent's holds (not while a decision is open)."
      ],
      "discriminator": [
        183,
        18,
        70,
        156,
        148,
        109,
        161,
        34
      ],
      "accounts": [
        {
          "name": "operator",
          "signer": true,
          "relations": [
            "agent"
          ]
        },
        {
          "name": "agent"
        },
        {
          "name": "hold",
          "writable": true
        },
        {
          "name": "to",
          "writable": true
        },
        {
          "name": "token_program",
          "address": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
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
      "name": "write_prompt",
      "docs": [
        "Stage the next prompt (token ids, in chunks: a transaction carries ~250 tokens)."
      ],
      "discriminator": [
        169,
        126,
        19,
        3,
        178,
        20,
        191,
        139
      ],
      "accounts": [
        {
          "name": "operator",
          "signer": true,
          "relations": [
            "agent"
          ]
        },
        {
          "name": "agent"
        },
        {
          "name": "prompt",
          "writable": true,
          "relations": [
            "agent"
          ]
        }
      ],
      "args": [
        {
          "name": "offset",
          "type": "u16"
        },
        {
          "name": "tokens",
          "type": {
            "vec": "u32"
          }
        },
        {
          "name": "len",
          "type": "u16"
        }
      ]
    }
  ],
  "accounts": [
    {
      "name": "Agent",
      "discriminator": [
        47,
        166,
        112,
        147,
        155,
        197,
        86,
        7
      ]
    },
    {
      "name": "AgentConfig",
      "discriminator": [
        253,
        238,
        178,
        11,
        45,
        187,
        48,
        224
      ]
    },
    {
      "name": "Decision",
      "discriminator": [
        52,
        90,
        217,
        117,
        28,
        72,
        12,
        73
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
      "name": "PromptBuffer",
      "discriminator": [
        41,
        85,
        203,
        150,
        134,
        158,
        123,
        253
      ]
    }
  ],
  "events": [
    {
      "name": "AgentCreated",
      "discriminator": [
        237,
        44,
        61,
        111,
        90,
        251,
        241,
        34
      ]
    },
    {
      "name": "DecisionExecuted",
      "discriminator": [
        109,
        255,
        220,
        177,
        48,
        21,
        50,
        227
      ]
    },
    {
      "name": "DecisionRequested",
      "discriminator": [
        51,
        37,
        8,
        182,
        60,
        32,
        29,
        133
      ]
    },
    {
      "name": "Withdrawn",
      "discriminator": [
        20,
        89,
        223,
        198,
        194,
        124,
        219,
        13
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
      "name": "BadAnswers",
      "msg": "allowed replies invalid (1-32, 1-4 tokens each, distinct, valid action)"
    },
    {
      "code": 6002,
      "name": "Locked",
      "msg": "tokens are locked after the first decision"
    },
    {
      "code": 6003,
      "name": "TooManyMints",
      "msg": "at most 8 tokens"
    },
    {
      "code": 6004,
      "name": "BadMint",
      "msg": "bad token mint"
    },
    {
      "code": 6005,
      "name": "DecisionOpen",
      "msg": "a decision is open"
    },
    {
      "code": 6006,
      "name": "NotAHold",
      "msg": "not one of this agent's token accounts"
    },
    {
      "code": 6007,
      "name": "PromptTooLong",
      "msg": "prompt empty or too long for the window"
    },
    {
      "code": 6008,
      "name": "WrongJob",
      "msg": "job does not belong to this decision"
    },
    {
      "code": 6009,
      "name": "NotFinal",
      "msg": "job is not final"
    },
    {
      "code": 6010,
      "name": "TooLate",
      "msg": "too late to execute; close the decision instead"
    },
    {
      "code": 6011,
      "name": "WrongState",
      "msg": "decision in wrong state"
    },
    {
      "code": 6012,
      "name": "RouteTampered",
      "msg": "route touched accounts it must not"
    },
    {
      "code": 6013,
      "name": "TradeTooBig",
      "msg": "route spent more than the decision allows"
    },
    {
      "code": 6014,
      "name": "Slippage",
      "msg": "received less than min_out"
    },
    {
      "code": 6015,
      "name": "NotClosable",
      "msg": "decision can't be closed yet"
    },
    {
      "code": 6016,
      "name": "ModelInactive",
      "msg": "model is not an active model in the proof registry"
    }
  ],
  "types": [
    {
      "name": "Agent",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "operator",
            "type": "pubkey"
          },
          {
            "name": "id",
            "type": "u64"
          },
          {
            "name": "name",
            "docs": [
              "UTF-8, zero-padded."
            ],
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "usdc_mint",
            "type": "pubkey"
          },
          {
            "name": "usdc_hold",
            "type": "pubkey"
          },
          {
            "name": "prompt",
            "type": "pubkey"
          },
          {
            "name": "mints",
            "type": {
              "array": [
                "pubkey",
                8
              ]
            }
          },
          {
            "name": "holds",
            "type": {
              "array": [
                "pubkey",
                8
              ]
            }
          },
          {
            "name": "n_mints",
            "type": "u8"
          },
          {
            "name": "answers",
            "type": {
              "array": [
                {
                  "defined": {
                    "name": "AgentAnswer"
                  }
                },
                32
              ]
            }
          },
          {
            "name": "answers_len",
            "type": "u8"
          },
          {
            "name": "max_reply",
            "type": "u8"
          },
          {
            "name": "next_decision",
            "type": "u64"
          },
          {
            "name": "open",
            "type": "bool"
          },
          {
            "name": "open_index",
            "type": "u64"
          },
          {
            "name": "executed",
            "type": "u64"
          },
          {
            "name": "created_ts",
            "type": "i64"
          },
          {
            "name": "bump",
            "type": "u8"
          },
          {
            "name": "model",
            "docs": [
              "proof-registry Model every decision of this agent is proved against (chosen at creation)."
            ],
            "type": "pubkey"
          }
        ]
      }
    },
    {
      "name": "AgentAnswer",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "tokens",
            "type": {
              "array": [
                "u32",
                4
              ]
            }
          },
          {
            "name": "len",
            "type": "u8"
          },
          {
            "name": "kind",
            "type": "u8"
          },
          {
            "name": "slot",
            "type": "u8"
          },
          {
            "name": "pct",
            "type": "u8"
          }
        ]
      }
    },
    {
      "name": "AgentConfig",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "admin",
            "type": "pubkey"
          },
          {
            "name": "treasury",
            "docs": [
              "Receives the per-decision protocol fee."
            ],
            "type": "pubkey"
          },
          {
            "name": "model",
            "docs": [
              "Default model (agents created before per-agent models are migrated to it), and the prover",
              "assigned to jobs (Pubkey::default = any bonded prover)."
            ],
            "type": "pubkey"
          },
          {
            "name": "prover",
            "type": "pubkey"
          },
          {
            "name": "usdc_mint",
            "type": "pubkey"
          },
          {
            "name": "job_fee_lamports",
            "docs": [
              "Escrowed for the prover in each job, and paid to the treasury per decision."
            ],
            "type": "u64"
          },
          {
            "name": "decision_fee_lamports",
            "type": "u64"
          },
          {
            "name": "attest_secs",
            "type": "u32"
          },
          {
            "name": "execute_secs",
            "docs": [
              "After the challenge window ends, how long the operator has to execute."
            ],
            "type": "u32"
          },
          {
            "name": "agents",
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
      "name": "AgentCreated",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "agent",
            "type": "pubkey"
          },
          {
            "name": "operator",
            "type": "pubkey"
          }
        ]
      }
    },
    {
      "name": "AnswerArg",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "tokens",
            "type": {
              "vec": "u32"
            }
          },
          {
            "name": "kind",
            "type": "u8"
          },
          {
            "name": "slot",
            "type": "u8"
          },
          {
            "name": "pct",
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
            "name": "treasury",
            "type": "pubkey"
          },
          {
            "name": "prover",
            "type": "pubkey"
          },
          {
            "name": "job_fee_lamports",
            "type": "u64"
          },
          {
            "name": "decision_fee_lamports",
            "type": "u64"
          },
          {
            "name": "attest_secs",
            "type": "u32"
          },
          {
            "name": "execute_secs",
            "type": "u32"
          }
        ]
      }
    },
    {
      "name": "Decision",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "agent",
            "type": "pubkey"
          },
          {
            "name": "index",
            "type": "u64"
          },
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "state",
            "type": "u8"
          },
          {
            "name": "requested_ts",
            "type": "i64"
          },
          {
            "name": "prompt_len",
            "type": "u16"
          },
          {
            "name": "prompt_hash",
            "docs": [
              "sha256 of the prompt's token ids (u32 LE); the prompt itself is in the request's log."
            ],
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "answer",
            "docs": [
              "Index of the matched allowed reply (NO_ANSWER if none), and the action it named."
            ],
            "type": "u8"
          },
          {
            "name": "kind",
            "type": "u8"
          },
          {
            "name": "slot",
            "type": "u8"
          },
          {
            "name": "pct",
            "type": "u8"
          },
          {
            "name": "spent",
            "type": "u64"
          },
          {
            "name": "received",
            "type": "u64"
          },
          {
            "name": "executed_ts",
            "type": "i64"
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
            "name": "bump",
            "type": "u8"
          }
        ]
      }
    },
    {
      "name": "DecisionExecuted",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "agent",
            "type": "pubkey"
          },
          {
            "name": "index",
            "type": "u64"
          },
          {
            "name": "answer",
            "type": "u8"
          },
          {
            "name": "spent",
            "type": "u64"
          },
          {
            "name": "received",
            "type": "u64"
          }
        ]
      }
    },
    {
      "name": "DecisionRequested",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "agent",
            "type": "pubkey"
          },
          {
            "name": "index",
            "type": "u64"
          },
          {
            "name": "job",
            "type": "pubkey"
          },
          {
            "name": "prompt_hash",
            "type": {
              "array": [
                "u8",
                32
              ]
            }
          },
          {
            "name": "prompt",
            "docs": [
              "The full prompt, as token ids: anyone can decode it and read what the agent saw."
            ],
            "type": {
              "vec": "u32"
            }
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
      "name": "PromptBuffer",
      "docs": [
        "Staging area for the next prompt, reused for every decision."
      ],
      "serialization": "bytemuck",
      "repr": {
        "kind": "c"
      },
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "agent",
            "type": "pubkey"
          },
          {
            "name": "len",
            "type": "u16"
          },
          {
            "name": "_pad",
            "type": {
              "array": [
                "u8",
                2
              ]
            }
          },
          {
            "name": "tokens",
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
      "name": "Withdrawn",
      "type": {
        "kind": "struct",
        "fields": [
          {
            "name": "agent",
            "type": "pubkey"
          },
          {
            "name": "hold",
            "type": "pubkey"
          },
          {
            "name": "amount",
            "type": "u64"
          }
        ]
      }
    }
  ]
} as const;
