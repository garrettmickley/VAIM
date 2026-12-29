use super::*;
use tokio::sync::mpsc::Receiver;

type Outgoing = Receiver<crate::network::Command>;

fn add_pending(app: &mut App, name: &str) -> Card {
    let record = app.me.as_ref().unwrap().record.clone();
    let card = Identity::default().card(record, name.into());
    app.prefs.add(card.clone(), "Buddies", false).unwrap();
    card
}

fn expect_request(outgoing: &mut Outgoing, peer: &Card) {
    let (to, body, _, lookup) = outgoing.try_recv().expect("expected a buddy request");
    assert_eq!(lookup, crate::network::Lookup::Fresh);
    assert_eq!(to.id, peer.id);
    assert!(matches!(body, Body::Request));
}

#[test]
fn idle_ui_wakes_for_the_next_due_buddy_action() {
    let (_dir, mut app, peer) = tests::setup();
    let now = Instant::now() + PRESENCE_TIMEOUT;
    app.next_ping = now + PRESENCE_INTERVAL;
    assert_eq!(app.next_buddy_deadline(), Some(app.next_ping));

    app.prefs.buddies.get_mut(&peer.id).unwrap().accepted = false;
    app.send_buddy_request(peer.id.clone(), now);
    assert_eq!(app.next_buddy_deadline(), Some(now + INVITE_RETRY_INTERVAL));

    app.prefs.buddies.get_mut(&peer.id).unwrap().accepted = true;
    app.receive(Packet {
        from: peer.clone(),
        body: app.presence(),
    });
    let expires = now + Duration::from_secs(3);
    app.live.get_mut(&peer.id).unwrap().seen = expires - PRESENCE_TIMEOUT;
    assert_eq!(app.next_buddy_deadline(), Some(expires));

    app.clear_buddy_session(&peer.id);
    app.prefs.buddies.clear();
    assert_eq!(app.next_buddy_deadline(), None);
    app.me = None;
    assert_eq!(app.next_buddy_deadline(), None);
}

#[test]
fn each_new_invite_sends_immediately_and_retries_on_its_own_minute() {
    let (_dir, mut app, _) = tests::setup();
    app.prefs.buddies.clear();
    let (link, mut outgoing) = Link::test_channel();
    app.link = Some(link);
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);

    let first = add_pending(&mut app, "First");
    app.send_buddy_request(first.id.clone(), at(0));
    expect_request(&mut outgoing, &first);
    let second = add_pending(&mut app, "Second");
    app.send_buddy_request(second.id.clone(), at(10));
    expect_request(&mut outgoing, &second);

    for seconds in [15, 30, 45, 59] {
        app.update_buddy_timers(at(seconds));
        assert!(outgoing.try_recv().is_err());
    }
    app.update_buddy_timers(at(60));
    expect_request(&mut outgoing, &first);
    app.update_buddy_timers(at(69));
    assert!(outgoing.try_recv().is_err());
    app.update_buddy_timers(at(70));
    expect_request(&mut outgoing, &second);
    assert!(outgoing.try_recv().is_err());
}

#[test]
fn reconnect_and_wake_send_one_request_then_restart_the_minute() {
    let (_dir, mut app, peer) = tests::setup();
    app.prefs.buddies.get_mut(&peer.id).unwrap().accepted = false;
    let (link, mut outgoing) = Link::test_channel();
    app.link = Some(link);
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    app.reset_buddy_timers(at(0));
    app.update_buddy_timers(at(0));
    expect_request(&mut outgoing, &peer);
    let local = app.me.take();
    app.update_buddy_timers(at(65));
    assert!(outgoing.try_recv().is_err());

    app.me = local;
    app.reset_buddy_timers(at(80));
    app.update_buddy_timers(at(80));
    expect_request(&mut outgoing, &peer);
    app.update_buddy_timers(at(139));
    assert!(outgoing.try_recv().is_err());
    app.update_buddy_timers(at(140));
    expect_request(&mut outgoing, &peer);

    app.update_buddy_timers(at(600));
    expect_request(&mut outgoing, &peer);
    app.update_buddy_timers(at(600));
    app.update_buddy_timers(at(659));
    assert!(outgoing.try_recv().is_err());
    app.update_buddy_timers(at(660));
    expect_request(&mut outgoing, &peer);
    assert!(outgoing.try_recv().is_err());
}

#[test]
fn accepted_buddies_get_presence_checks_while_canceled_invites_stay_quiet() {
    let (_dir, mut app, peer) = tests::setup();
    app.prefs.buddies.get_mut(&peer.id).unwrap().accepted = false;
    let blocked = add_pending(&mut app, "Blocked");
    let removed = add_pending(&mut app, "Removed");
    let (link, mut outgoing) = Link::test_channel();
    app.link = Some(link);
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    app.reset_buddy_timers(start);
    app.update_buddy_timers(start);
    for _ in 0..3 {
        assert!(matches!(outgoing.try_recv().unwrap().1, Body::Request));
    }

    app.receive(Packet {
        from: peer.clone(),
        body: Body::Accept,
    });
    assert!(matches!(
        outgoing.try_recv().unwrap().1,
        Body::Presence { .. }
    ));
    app.apply_buddy_action(BuddyAction::Block, &blocked.id, &Context::default())
        .unwrap();
    assert!(matches!(outgoing.try_recv().unwrap().1, Body::Bye));
    app.apply_buddy_action(BuddyAction::Remove, &removed.id, &Context::default())
        .unwrap();

    for seconds in [15, 30, 45, 60, 75, 90, 105, 120] {
        app.update_buddy_timers(at(seconds - 1));
        assert!(outgoing.try_recv().is_err());
        app.update_buddy_timers(at(seconds));
        let (to, body, _, _) = outgoing.try_recv().expect("expected a presence check");
        assert_eq!(to.id, peer.id);
        assert!(matches!(body, Body::Ping));
        assert!(outgoing.try_recv().is_err());
    }
}
