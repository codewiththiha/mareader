use mareader_dict::{Dictionaries, Query, Reply};

pub(crate) fn ask(dicts: &mut Dictionaries, query: Query) -> Reply {
    let ticket = dicts.ask(query);
    let (_, mut replies) = dicts.poll();
    assert_eq!(replies.len(), 1);
    let reply = replies.remove(0);
    assert_eq!(reply.ticket, ticket);
    reply
}
