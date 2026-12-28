use crate::model::Chat;
use grammers_client::{peer::Peer, tl};
use grammers_session::types::PeerRef;
use tl::enums::{DialogFilter, InputPeer};

pub fn names(filters: &[DialogFilter]) -> Vec<(usize, String)> {
    filters
        .iter()
        .filter_map(|f| {
            let (id, t, icon) = match f {
                DialogFilter::Filter(x) => (x.id, &x.title, &x.emoticon),
                DialogFilter::Chatlist(x) => (x.id, &x.title, &x.emoticon),
                _ => return None,
            };
            let tl::enums::TextWithEntities::Entities(text) = t;
            let name = if let Some(e) = icon {
                format!("{e} {}", text.text)
            } else {
                text.text.clone()
            };
            Some((id as usize + 100, name))
        })
        .collect()
}
pub fn matches(
    f: &DialogFilter,
    peer: &Peer,
    unread: i32,
    archived: bool,
    muted: bool,
) -> Option<usize> {
    let has = |list: &[InputPeer]| {
        list.iter().any(|p| match p {
            InputPeer::Empty => false,
            InputPeer::PeerSelf => matches!(peer,Peer::User(u) if u.is_self()),
            _ => PeerRef::from(p).id == peer.id(),
        })
    };
    let accepts = match f {
        DialogFilter::Default => return None,
        DialogFilter::Chatlist(x) => {
            return (has(&x.pinned_peers) || has(&x.include_peers)).then_some(100 + x.id as usize);
        }
        DialogFilter::Filter(x) => x,
    };
    let f = accepts;
    if has(&f.exclude_peers) {
        return None;
    }
    let included = has(&f.pinned_peers) || has(&f.include_peers);
    let category = match peer {
        Peer::User(u) if u.is_bot() => f.bots,
        Peer::User(u) if u.contact() || u.is_self() => f.contacts,
        Peer::User(_) => f.non_contacts,
        Peer::Channel(_) => f.broadcasts,
        _ => f.groups,
    };
    let excluded = (f.exclude_archived && archived)
        || (f.exclude_read && unread == 0)
        || (f.exclude_muted && muted);
    (included || category && !excluded).then_some(100 + f.id as usize)
}
pub fn visible(c: &Chat, filter: usize) -> bool {
    match filter {
        0 => !c.archived,
        1 => !c.group && !c.channel,
        2 => c.unread > 0,
        3 => c.group,
        4 => c.channel,
        5 => c.archived,
        _ => c.folders.contains(&filter),
    }
}
#[test]
fn filter_membership() {
    let c = Chat {
        folders: vec![103],
        unread: 2,
        archived: true,
        ..Default::default()
    };
    assert!(visible(&c, 103) && visible(&c, 5) && visible(&c, 2));
    assert!(!visible(&c, 0) && !visible(&c, 104));
}
