//! The requests that change a character already on the roster, and the list
//! read that follows a roster change.

use super::*;

/// What a rename on a live lobby handle produced.
pub enum RenameOutcome {
    /// The server renamed the character and the handle holds the refreshed
    /// roster.
    Renamed(LobbyHandle),
    /// The server refused the name. The handle stays open.
    Refused {
        handle: LobbyHandle,
        refusal: LobbyRefusal,
    },
}

/// What a delete on a live lobby handle produced.
pub enum DeleteOutcome {
    /// The server deleted the character and the handle holds the refreshed
    /// roster.
    Deleted(LobbyHandle),
    /// The server refused the delete. The handle stays open.
    Refused {
        handle: LobbyHandle,
        refusal: LobbyRefusal,
    },
}

impl LobbyHandle {
    /// Sends the 0x28 rename of a rename-required character. On success a
    /// PlayOnline sign-in reloads its content ID list, then the 0x1F asks for
    /// the roster again (docs/charts/lobby-content-list-reload.md).
    pub async fn rename_character(
        mut self,
        auth: &AuthSession,
        char_id: u32,
        new_name: &str,
    ) -> Result<RenameOutcome> {
        let request = build_view_rename(char_id, 0, new_name, &mut self.wire);
        self.view.write_all(&request).await?;
        self.view.flush().await?;
        tracing::debug!(char_id, new_name, "lobby handle: 0x28 rename sent");
        if let Err(err) = read_create_reply(&mut self.view, "rename character").await {
            let Some(refusal) = LobbyRefusal::of(&err) else {
                return Err(err.context("0x28 rename response"));
            };
            tracing::info!(
                code = refusal.code,
                new_name,
                "lobby handle: rename refused"
            );
            // LSB steps its key counter on an error reply to 0x28
            // (view_session.cpp stepsKeyOnError).
            self.wire.on_key_advancing_reply();
            return Ok(RenameOutcome::Refused {
                handle: self,
                refusal,
            });
        }
        self.wire.on_key_advancing_reply();
        if let Some(pol) = &auth.playonline {
            pol.reload_content_links().await;
        }
        request_player_data(
            &mut self.view,
            &mut self.data,
            &mut self.wire,
            DataConnection::Kept,
        )
        .await
        .context("0x1F after rename")?;
        self.read_roster(auth.account_id, "rename").await?;
        tracing::info!(char_id, new_name, "lobby handle: character renamed");
        Ok(RenameOutcome::Renamed(self))
    }

    /// Sends the 0x14 and refreshes the roster. A server refusal hands this
    /// handle back with the roster unchanged, as the game keeps the character.
    pub async fn delete_character(
        mut self,
        auth: &AuthSession,
        char_id: u32,
    ) -> Result<DeleteOutcome> {
        let world_char_id = self
            .chars
            .iter()
            .find(|slot| slot.char_id == char_id)
            .map_or(0, |slot| u32::from(slot.world_char_id));
        let pkt = build_delete_char(char_id, world_char_id, &mut self.wire);
        self.view.write_all(&pkt).await?;
        self.view.flush().await?;
        tracing::debug!(char_id, "lobby handle: 0x14 delete-char sent");

        if let Err(err) = read_create_reply(&mut self.view, "delete character").await {
            let Some(refusal) = LobbyRefusal::of(&err) else {
                return Err(err.context("0x14 delete-char response"));
            };
            tracing::info!(code = refusal.code, char_id, "lobby handle: delete refused");
            // LSB does not step its key counter on an error reply to 0x14
            // (view_session.cpp stepsKeyOnError).
            return Ok(DeleteOutcome::Refused {
                handle: self,
                refusal,
            });
        }
        self.wire.on_key_advancing_reply();
        if let Some(pol) = &auth.playonline {
            pol.reload_content_links().await;
        }

        self.read_roster(auth.account_id, "delete").await?;
        Ok(DeleteOutcome::Deleted(self))
    }

    /// Sends the 0xA1 and replaces the roster with the list that answers it.
    pub(super) async fn read_roster(&mut self, account_id: u32, after: &str) -> Result<()> {
        let req_a1 = build_data_a1(account_id, 0, &self.wire.data_identifier());
        self.data.write_all(&req_a1).await?;
        self.data.flush().await?;

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (_, caps) = read_data_charlist(&mut self.data)
            .await
            .with_context(|| format!("reading 0xA1 char-list refresh after {after}"))?;
        self.server_caps = caps;
        let slots = parse_view_chr_info2(&mut self.view)
            .await
            .with_context(|| format!("reading chr_info2 refresh after {after}"))?;
        self.wire.on_key_advancing_reply();
        (self.chars, self.content_ids, self.create_content_id) = roster(slots);
        tracing::info!(
            total = self.chars.len(),
            after,
            "lobby handle: char list refreshed"
        );
        Ok(())
    }
}
