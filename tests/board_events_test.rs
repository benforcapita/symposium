use symposium::board::events::{BoardEvent, BoardEventHub};

#[tokio::test]
async fn event_hub_broadcasts_ticket_updates() {
    let hub = BoardEventHub::default();
    let mut receiver = hub.subscribe();

    hub.publish(BoardEvent::TicketMoved {
        ticket_id: "local-1".into(),
        state: "Done".into(),
    });

    let event = receiver.recv().await.unwrap();
    assert_eq!(event.kind(), "ticket_moved");
}
