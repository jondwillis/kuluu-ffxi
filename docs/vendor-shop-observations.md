# Vendor transaction prompts

## Recorded baseline

Cleanup, character 3 on account 1001, visited Arlenne 17723446 in Northern San d'Oria.
The local fixture used GM5, 10,000 gil, and the same inventory in both clients.
Fixture snapshots match byte for byte before setup.
Each trial restored inventory, equipment, health, GM level, and position after normal shutdown.

The reference pin was `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable SHA256 was `f864fbad908dc802aaafe1e501cce6a03b2ea14c912572684037002520606434`.
The game DLL SHA256 was `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
The muted baseline launcher used 1280x720, retail install data, and empty overrides.
Effective host settings matched the preceding recorded baseline readback.
Those settings do not establish the original provenance of every port feature.

Native source `18dcc493ce26821e7769f92eeff827c0fc5ba470` supplied the comparison before correction.
Its executable SHA256 was `d583f9137d356598ef7ef994bef8cfebdc9791f531040bb4774ef7333db2b8e7`.
Full identities, settings, ordered inputs, inspected frames, and restoration evidence remain under `artifacts/input-acceptance-20261105/shop/`.

## Confirmation contract

The one-item purchase prompt showed Buy followed by Cancel, initially selecting Cancel.
Confirming without navigation returned to the list without purchasing.
Selecting Buy explicitly purchased one Ash Club for 74 gil.

The sale prompt showed Sell followed by Cancel, initially selecting Cancel.
Confirming without navigation returned to the list, retaining the club and gil.
Selecting Sell explicitly removed the club and added its quoted 17 gil.
Opening a subsequent prompt selected Cancel again.
The observed gil sequence was 10,000, 9,926, then 9,943.

Native instead showed Yes and No, selecting Yes initially.
The native confirmation owner must preserve transaction identity while opening on Cancel.
An untouched purchase confirmation must send no purchase command.
An untouched sale confirmation must cancel the pending appraisal without confirming a sale.
Explicit transaction selection must submit once and preserve existing queue-failure recovery.

## Scope and separate differences

Reference sale appraisal and confirmation were separate stages for the recorded club.
Its picker retained Sell after closing and reopening the same vendor.
Its sell list retained grey inventory rows that native omitted.
These observations remain separate from the prompt-label and initial-focus correction.

The trial used tool-driven Numpad Enter for confirmation.
Acquisition probes varied repetition and hold duration; they establish no physical key-binding or timing rule.
Local GM positioning commands were server setup controls, rather than reference-client feature evidence.

Pointer activation, stacked quantities, precise response timing, grey-row transaction eligibility, and other lifecycle branches were not observed.
No timing or image-similarity tolerance is defined here.
Prompt labels, order, initial focus, and semantic cancellation or transaction outcomes must match exactly.
