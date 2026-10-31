use super::DecodeError;

/// One s2c 0x021 `GP_SERV_COMMAND_ITEM_TRADE_REQ`: a player asks to trade.
///
/// Body: `UniqueNo` u32 @ 0, `ActIndex` u16 @ 4
/// (`vendor/server/src/map/packets/s2c/0x021_item_trade_req.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeRequest {
    pub unique_no: u32,
    pub act_index: u16,
}

impl TradeRequest {
    pub(crate) const SIZE: usize = 6;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        Ok(Self {
            unique_no: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            act_index: u16::from_le_bytes([body[4], body[5]]),
        })
    }
}

/// `GP_ITEM_TRADE_RES_KIND` (`vendor/server/src/map/packets/s2c/0x022_item_trade_res.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeResultKind {
    Start,
    Cancel,
    /// The named player pressed OK.
    Make,
    MakeCancel,
    /// ErrEtc, ErrNoSearchYou, ErrNowReq, ErrYouTrade, ErrLogout, or an unknown value.
    Error(u32),
    End,
}

/// One s2c 0x022 `GP_SERV_COMMAND_ITEM_TRADE_RES`: a trade state change about
/// the player `unique_no`.
///
/// Body: `UniqueNo` u32 @ 0, `Kind` u32 @ 4, `ActIndex` u16 @ 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeResult {
    pub unique_no: u32,
    pub kind: TradeResultKind,
    pub act_index: u16,
}

impl TradeResult {
    pub(crate) const SIZE: usize = 10;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let kind = match u32::from_le_bytes(body[4..8].try_into().unwrap()) {
            0 => TradeResultKind::Start,
            1 => TradeResultKind::Cancel,
            2 => TradeResultKind::Make,
            3 => TradeResultKind::MakeCancel,
            9 => TradeResultKind::End,
            other => TradeResultKind::Error(other),
        };
        Ok(Self {
            unique_no: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            kind,
            act_index: u16::from_le_bytes([body[8], body[9]]),
        })
    }
}

/// One trade slot update: s2c 0x025 `GP_SERV_COMMAND_ITEM_TRADE_MYLIST` (own
/// side) or s2c 0x023 `GP_SERV_COMMAND_ITEM_TRADE_LIST` (partner side).
/// Slot 0 is gil (`count` is the amount); slots 1..=8 are items. A zero count
/// is an empty slot (LSB sends item 0xFFFF for it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeSlot {
    pub trade_index: u8,
    pub item_no: u16,
    pub count: u32,
    /// Own inventory slot (0x025 only; 0 for the partner side).
    pub inv_index: u8,
}

impl TradeSlot {
    pub(crate) const MINE_SIZE: usize = 8;
    pub(crate) const THEIRS_SIZE: usize = 10;

    /// 0x025 body: `ItemNum` u32 @ 0, `ItemNo` u16 @ 4, `TradeIndex` u8 @ 6,
    /// `ItemIndex` u8 @ 7.
    pub fn decode_mine(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::MINE_SIZE {
            return Err(DecodeError::Truncated(Self::MINE_SIZE, body.len()));
        }
        Ok(Self {
            count: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            item_no: u16::from_le_bytes([body[4], body[5]]),
            trade_index: body[6],
            inv_index: body[7],
        })
    }

    /// 0x023 body: `ItemNum` u32 @ 0, `TradeCounter` u16 @ 4, `ItemNo` u16 @ 6,
    /// `ItemFreeSpaceNum` u8 @ 8, `TradeIndex` u8 @ 9, `Attr` [u8; 24] @ 10.
    pub fn decode_theirs(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::THEIRS_SIZE {
            return Err(DecodeError::Truncated(Self::THEIRS_SIZE, body.len()));
        }
        Ok(Self {
            count: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            item_no: u16::from_le_bytes([body[6], body[7]]),
            trade_index: body[9],
            inv_index: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_request_and_result_offsets() {
        let mut body = [0u8; TradeResult::SIZE];
        body[0..4].copy_from_slice(&6u32.to_le_bytes());
        body[4..6].copy_from_slice(&0x0400u16.to_le_bytes());
        assert_eq!(
            TradeRequest::decode(&body).unwrap(),
            TradeRequest {
                unique_no: 6,
                act_index: 0x0400
            }
        );
        for (raw, kind) in [
            (0, TradeResultKind::Start),
            (1, TradeResultKind::Cancel),
            (2, TradeResultKind::Make),
            (7, TradeResultKind::Error(7)),
            (9, TradeResultKind::End),
        ] {
            body[4..8].copy_from_slice(&(raw as u32).to_le_bytes());
            body[8..10].copy_from_slice(&0x0402u16.to_le_bytes());
            let result = TradeResult::decode(&body).unwrap();
            assert_eq!(
                (result.unique_no, result.kind, result.act_index),
                (6, kind, 0x0402)
            );
        }
    }

    #[test]
    fn decodes_both_slot_layouts() {
        let mut mine = [0u8; TradeSlot::MINE_SIZE];
        mine[0..4].copy_from_slice(&1u32.to_le_bytes());
        mine[4..6].copy_from_slice(&16534u16.to_le_bytes());
        mine[6] = 1;
        mine[7] = 5;
        assert_eq!(
            TradeSlot::decode_mine(&mine).unwrap(),
            TradeSlot {
                trade_index: 1,
                item_no: 16534,
                count: 1,
                inv_index: 5
            }
        );
        let mut theirs = [0u8; TradeSlot::THEIRS_SIZE + 24];
        theirs[0..4].copy_from_slice(&3u32.to_le_bytes());
        theirs[6..8].copy_from_slice(&0xFFFFu16.to_le_bytes());
        theirs[9] = 0;
        let gil = TradeSlot::decode_theirs(&theirs).unwrap();
        assert_eq!((gil.trade_index, gil.item_no, gil.count), (0, 0xFFFF, 3));
    }

    #[test]
    fn rejects_truncated_bodies() {
        assert!(TradeRequest::decode(&[0; 5]).is_err());
        assert!(TradeResult::decode(&[0; 9]).is_err());
        assert!(TradeSlot::decode_mine(&[0; 7]).is_err());
        assert!(TradeSlot::decode_theirs(&[0; 9]).is_err());
    }
}
