# Seasonal Moogle comparisons, 2 December 2026

Both clients used game 30261102_0 on the private xi-survey fixture. Its server image digest was `3177d4f6aeffc68968a8c2405a8ccfc57068940444840f16a1d91aeb8c5d31db`.

The MacBook reference used pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. The November game DLL SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`. Both reference launches verified all 36 baseline FX settings. They used the control addon, the default font, empty texture and DAT overrides, and no-device audio.

The Mac mini ran Kuluu with the baseline menu and isolated Reference Minimum settings at 30 FPS. Its executable SHA-256 was `07d194559a2e8111dcaac908acef1c3595580f5e16f259300b8796808328560b`. Frames and receipts are under `artifacts/implement-d353-season/`.

## Smithy Moogle

Surveythrr and Surveythrn traded a Fire Crystal to actor 17748198 in Metalworks. The synthetic actor overlay requested event 1059 with parameter zero set to 21540. The reference launch was `baseline-2re__u0a`.

Both clients rendered “Reforge the dragon fangs?” with the item name highlighted. The reference also showed the item's statistics above chat. Kuluu displayed the chat line alone. Compare `ref-smithy-confirm.png` and `k-smithy-21540.png`.

Advancing opened “Proceed with the reforging?” with Yes and No in that order. Both defaulted to No. Accepting No dismissed the query. Repeating the trade, moving up once and accepting Yes also dismissed it. Both clients returned to the world. The overlay supplied the event and parameters. Real weapon eligibility and inventory exchange require a separate server fixture.

## Festive Moogle

Both private characters were staged with 40 occupied inventory slots, one red Mog Pell and no Echad ring in any storage. The reference's Pell occupied slot 16. Kuluu's Pell occupied slot 13. The stock Festive Moogle was actor 17727622 in Port San d'Oria.

The reference launch was `baseline-whyh0k_d`. Trade the Pell, select Equipment and Echad ring, then confirm “You know it, poet.” The reference displayed “You cannot obtain the echad ring. Come back after sorting your inventory.” Its inventory retained the Pell, with all 40 slots occupied and no ring.

Kuluu rendered the same refusal and highlighted the same item name. Its chat receipt used game-message mode 142. The private database readbacks retained one red Pell, all 40 occupied slots and zero Echad rings for each character. Compare `ref-pell-receipt.png` and `k-pell-receipt.png`. The reference also showed the ring's item card during confirmation. That presentation difference remains with the existing item-card work.

Both clients exited. The lock release restored the private database, verified its baseline checksum and released the server.
