# Child particle colour: parent copy, then random draw

Read from game 30261102_0. Nothing was run.

## Colour draw after the parent colour copy

Question: a child particle has creation op `0x48` (copy the parent's colour) and then op `0x17` (random colour range).
Does the random draw change the copied colour, or does the copy win?

### Rule

- The client runs the creation ops one by one in record order. No op is delayed or sorted.
- Op `0x16` sets the stored colour of the new element: red, green, blue and alpha.
- Op `0x48` replaces all four with the parent element's stored colour at that moment. Without a parent element it does nothing.
- Op `0x17` holds one limit each for red, green and blue. For each channel the client draws its own number and adds it to the stored colour.
  The number is a whole number from 0 to limit - 1. A limit of 0 adds nothing. Alpha does not change.
- The sum is kept in one byte. Above 255 it wraps to a low value; it does not stop at 255.
- Op `0x18` adds one number, drawn with one limit, to all three channels.
- So with `0x48` before `0x17`, the child has the parent's colour plus its own draw.
  With `0x17` before `0x48`, the copy removes the draw.

Inputs: the op order in the generator record, the three limits, and the parent's stored colour when the child starts.

### Where it was read

- Creation interpreter `f_1004e8d0`: loop head `0x1004e91a`, step to the next op `0x100523bf`, op table `0x1005247c` (its first entry is op `0x01`).
- Ops: `0x16` at `0x10051cf1`, `0x17` at `0x10051daf`, `0x18` at `0x10051dfc`, `0x48` at `0x1004fe57`.
- Byte additions `f_1003e630` (red), `f_1003e640` (green), `f_1003e650` (blue). Random number below a limit: `f_1006bf60`.

### Unknowns

- How a drawn child looks beside its siblings on screen. No element colour was read from a running client.
- Whether a colour track of the child replaces the draw in a later update. The element updater was not read for this chart.
- Whether a shipped effect reaches the wrap above 255.
