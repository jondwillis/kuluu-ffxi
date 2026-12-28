//! The rows of the search server: player search, party member list and linkshell roster.

use kuluu_snapshot as wire;

pub(super) fn party_member_list_to_wire(
    list: &crate::state::PartyMemberList,
) -> wire::PartyMemberListView {
    use crate::state::PartyMemberList;
    use ffxi_proto::search::player_flag;
    use wire::PartyMemberListState as State;
    let (state, rows) = match list {
        PartyMemberList::Idle => (State::Idle, Vec::new()),
        PartyMemberList::Pending { .. } => (State::Pending, Vec::new()),
        PartyMemberList::Unavailable { .. } => (State::Unavailable, Vec::new()),
        PartyMemberList::Rows { members, .. } => (
            State::Rows,
            members
                .iter()
                .map(|m| wire::PartyMemberListRow {
                    name: m.name.clone(),
                    leader: m.has_flag(player_flag::PARTY_LEADER),
                    anonymous: m.has_flag(player_flag::ANONYMOUS),
                    jobs: m.jobs.map(|j| (j.main, j.sub)),
                    levels: m.levels.map(|l| (l.main, l.sub)),
                    race: m.race,
                    nation: m.nation,
                    rank: m.rank,
                    id: m.id,
                    comment: m.comment(),
                })
                .collect(),
        ),
    };
    wire::PartyMemberListView { state, rows }
}

pub(super) fn player_search_to_wire(search: &crate::state::PlayerSearch) -> wire::PlayerSearchView {
    use crate::state::PlayerSearch;
    use ffxi_proto::search::player_flag;
    use wire::PlayerSearchState as State;
    let (state, revision, scope, total, players) = match search {
        PlayerSearch::Idle => (State::Idle, 0, Default::default(), 0, &[][..]),
        PlayerSearch::Pending { revision, scope } => {
            (State::Pending, *revision, *scope, 0, &[][..])
        }
        PlayerSearch::Unavailable { revision, scope } => {
            (State::Unavailable, *revision, *scope, 0, &[][..])
        }
        PlayerSearch::Rows {
            revision,
            scope,
            total,
            players,
        } => (State::Rows, *revision, *scope, *total, &players[..]),
    };
    wire::PlayerSearchView {
        state,
        revision,
        scope,
        total,
        rows: players
            .iter()
            .map(|p| wire::PlayerSearchRow {
                name: p.name.clone(),
                zone: p.zone,
                anonymous: p.has_flag(player_flag::ANONYMOUS),
                jobs: p.jobs.map(|j| (j.main, j.sub)),
                levels: p.levels.map(|l| (l.main, l.sub)),
                race: p.race,
                nation: p.nation,
                nation_rank: p.rank,
                seeking: p.has_flag(player_flag::SEEKING_PARTY),
                auto_party: p.has_flag(player_flag::AUTO_PARTY),
                mentor: p.has_flag(player_flag::MENTOR),
                away: p.has_flag(player_flag::AWAY),
                languages: p.languages,
                id: p.id,
                comment: p.comment(),
            })
            .collect(),
    }
}

pub(super) fn linkshell_roster_to_wire(
    list: &crate::state::LinkshellRoster,
) -> wire::LinkshellRosterView {
    use crate::state::LinkshellRoster;
    use ffxi_proto::search::player_flag;
    use wire::LinkshellRosterState as State;
    let (state, shell_id, request, rows) = match list {
        LinkshellRoster::Idle => (State::Idle, 0, 0, Vec::new()),
        LinkshellRoster::Pending { shell_id, request } => {
            (State::Pending, *shell_id, *request, Vec::new())
        }
        LinkshellRoster::Unavailable { shell_id, request } => {
            (State::Unavailable, *shell_id, *request, Vec::new())
        }
        LinkshellRoster::Rows {
            shell_id,
            request,
            members,
        } => (
            State::Rows,
            *shell_id,
            *request,
            members
                .iter()
                .map(|m| wire::LinkshellRosterRow {
                    id: m.id,
                    name: m.name.clone(),
                    zone: m.zone,
                    anonymous: m.has_flag(player_flag::ANONYMOUS),
                    jobs: m.jobs.map(|j| (j.main, j.sub)),
                    levels: m.levels.map(|l| (l.main, l.sub)),
                    race: m.race,
                    nation: m.nation,
                    nation_rank: m.rank,
                    linkshell_rank: m.linkshell_rank(*shell_id),
                    worn_second: m
                        .linkshells
                        .is_some_and(|membership| membership.ids[1] == *shell_id),
                    in_party: m.has_flag(player_flag::IN_PARTY),
                    party_leader: m.has_flag(player_flag::PARTY_LEADER),
                })
                .collect(),
        ),
    };
    wire::LinkshellRosterView {
        state,
        shell_id,
        request,
        rows,
    }
}
