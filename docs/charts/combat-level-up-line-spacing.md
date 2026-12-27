# Level-up lines in the chat log

## Two attains-level lines from one experience award

Question: two "attains level" messages arrive together after one party kill. When does each line enter the log?

### Rule

A level-up line does not enter the log when its packet arrives. It waits in a message queue.
Each queued message has its own timer. No message waits for another message, a scroll step, or the end of an effect.

1. The s2c 0x029 and 0x02D handlers put the message in the queue. The message keeps the sender index and the target index.
2. On its first queue tick, a message with number 1, 9, 11, 50, 719, 811 or 813 starts to wait.
   - The target actor exists: the timer is 600.
   - The target actor does not exist: the timer is 60.
3. While the 600 timer runs, the client checks the target on each tick.
   - Target status 2 or 3: the timer is set to 60.
   - The target actor is gone, or the 600 runs out: the message is ready at once, with no 60.
4. While the 60 timer runs, it only counts down. At zero the line is released.
5. On release of message 9, the client checks the sender, who is the levelling player.
   - The sender actor exists and is shown: the client adds the line and, in the same call, starts the sender's level-up effect.
   - Otherwise: the client adds the line with no effect.

The unit is one sixtieth of a second. 600 is 10 s and 60 is 1 s.
Each tick subtracts the frame time, which is at least 1. [The movement step chart](movement-step-and-wall-correction.md) gives its source.

The timer is set at most twice: once on the first tick, and once to 60 when the target dies.
A later message does not reset it. The queue is emptied at a client session reset or teardown.

Two level-up messages for the same killed target that arrive in the same frame get the same timer values.
They are released in the same pass, in arrival order. The client adds no delay between the two lines.
If they arrive in different frames while the target is already dead, the arrival gap stays between the lines.

A released line is drawn into the log window when it is added. A plain line does not hold back the next one.
The window's page timer is armed only by prompt codes (byte 0x7F) in the text.

LSB sends message 9 in s2c 0x02D with the player as sender and the killed monster as target.
So the wait is for the death of that monster, then 1 s.

### Inputs

- Message number, sender index and target index from s2c 0x029 or 0x02D.
- Target actor presence and status (entity `+0x170`).
- Sender actor presence, its shown flag (`+0x120` bit 9), and its word at `+0x210`.
- Frame time.

### Where this was read

- Handlers: 0x029 `0x1009E8D0`, 0x02D `0x1009EB10`, registered at `0x10094190`.
- Queue insert `0x100AD660` and `0x100C3300`. Message record constructor `0x100C3060`.
- Queue tick `0x100C33D0`, called by `0x10093E30`. Per-message state and timers `0x100C3480`.
- Frame time `0x10014CF0`; the lower limit 1.0 is at `0x1032A61C`.
- Effect numbers by message: table `0x1035E570`. Message 9 uses 510, or 904 when the sender's `+0x210` word is not zero.
- Actor virtual `+0x2C4` (`0x100A9700`, vtable `0x1032E710`): adds the line through `0x10129090`,
  then starts routine `main` of file id effect number plus 2800 (3310 for effect 510).
- Log append `0x10127D80`, line draw `0x10128050`, text split `0x101280F0`, page timer `0x10127D30`.

### Unknowns

- The measured on-screen spacing of the two lines. No trial ran.
- Whether the log window animates a scroll when a line is added. The draw call `0x10137A70` was not followed.
- That the queue tick runs once in each drawn frame. It was inferred from its caller.
- That the shared text formatter (`0x100C1650`) finishes both lines at once. A pending resource could delay one line.
- That status 2 and 3 are the dead states. The meaning is inferred from the test.
- The meaning of the sender's `+0x210` word, and whether another actor class replaces virtual `+0x2C4`.
- What the effect routine itself shows or plays.
