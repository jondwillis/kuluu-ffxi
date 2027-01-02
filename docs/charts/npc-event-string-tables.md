# Event string table chart

Read from game 30261102_0 with `scripts/reference_function.py`. It confirms the reading by implement-5f9d-w58 (kuluu-next-dwfc.6.6).

## Event string read after a World Pass reply

Scenario: `Event opcode 0xB4 case 1 after s2c 0x059: the work string is the last staged event string, not the World Pass text`.

### Question

An event asks for a World Pass, the server answers with s2c 0x059, and the script then runs opcode 0xB4 case 1.
Which text does the script get: the World Pass text or the string that was staged before?

### Rule

The client keeps two string tables. Each has four slots of 0x100 bytes, and each write copies 16 bytes.

| Writer | Event string table | Pending string table |
|---|---|---|
| s2c 0x033, event start with strings | four slots | four slots |
| s2c 0x05D, pending strings | four slots | four slots |
| opcode 0xB4 case 4 | the named slot | the same slot |
| s2c 0x059, World Pass reply | slot 0 only | nothing |

- Opcode 0xB4 case 1 reads the pending table. It copies the slot to the script's work string and ends the text there.
- A slot number below 0 or above 3 reads slot 0.
- So after a World Pass reply, case 1 still gives the string from the last 0x033, 0x05D or case 4.
- The World Pass text is visible only to code that reads the event string table.

### Inputs

The order of these packets and instructions, and the slot number of case 1.

### Where it was read

- Opcode 0xB4: `f_100b0a00`, case 1 at `0x100B0AB0`, case 4 at `0x100B0B16`.
- s2c 0x059: `f_1009fa00`. s2c 0x05D: `f_100a0110`. s2c 0x033: `f_100a03c0`.
- Event string table `0x10489EB8`, pending string table `0x10489468`.

### Unknowns

- No installed event of game 30261102_0 that sends 0x87 or 0x88 reaches case 1; 47 event walks were cut short.

### Trial

A synthetic event confirmed the rule in both clients on 2027-01-02.
The record is `docs/event-pending-string-paired-implement-ae58-w5-20270102.json`.
