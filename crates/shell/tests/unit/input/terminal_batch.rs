use super::*;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

fn mouse_event(kind: MouseEventKind, column: u16, row: u16, modifiers: KeyModifiers) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers,
    })
}

fn collect_one_test_batch(source: &Rc<RefCell<VecDeque<Event>>>) -> Vec<Event> {
    let first = source
        .borrow_mut()
        .pop_front()
        .expect("test event source must not be empty");
    let poll_source = Rc::clone(source);
    let read_source = Rc::clone(source);
    collect_ready_terminal_event_batch(
        first,
        false,
        move || Ok(!poll_source.borrow().is_empty()),
        move || {
            read_source
                .borrow_mut()
                .pop_front()
                .ok_or_else(|| io::Error::other("test event source was exhausted"))
        },
    )
    .expect("collect terminal event batch")
}

#[test]
fn browser_motion_keeps_both_ends_of_a_burst_before_a_press() {
    let moved = |x| mouse_event(MouseEventKind::Moved, x, 5, KeyModifiers::NONE);
    let down = mouse_event(
        MouseEventKind::Down(MouseButton::Left),
        80,
        5,
        KeyModifiers::NONE,
    );
    let mut batch = vec![moved(1)];
    for x in 2..=80 {
        push_coalesced_terminal_event(&mut batch, moved(x), true);
    }
    push_coalesced_terminal_event(&mut batch, down.clone(), true);
    assert_eq!(batch, [moved(1), moved(80), down]);
}

#[test]
fn mouse_motion_flood_is_consumed_in_a_few_render_batches() {
    let source = Rc::new(RefCell::new(
        (0..10_000)
            .map(|index| {
                mouse_event(
                    MouseEventKind::Moved,
                    (index % 200) as u16,
                    (index % 80) as u16,
                    KeyModifiers::NONE,
                )
            })
            .collect::<VecDeque<_>>(),
    ));
    let mut rendered_events = Vec::new();
    let mut batch_count = 0;

    while !source.borrow().is_empty() {
        rendered_events.extend(collect_one_test_batch(&source));
        batch_count += 1;
    }

    assert_eq!(batch_count, 3);
    assert_eq!(rendered_events.len(), batch_count);
    assert_eq!(
        rendered_events.last(),
        Some(&mouse_event(
            MouseEventKind::Moved,
            (9_999 % 200) as u16,
            (9_999 % 80) as u16,
            KeyModifiers::NONE,
        ))
    );
}

#[test]
fn standalone_reader_skips_stale_hover_and_retains_press_paths_and_boundaries() {
    let hover = |column| mouse_event(MouseEventKind::Moved, column, 1, KeyModifiers::NONE);
    let mouse = |kind| mouse_event(kind, 1, 1, KeyModifiers::NONE);
    let down = mouse(MouseEventKind::Down(MouseButton::Left));
    let drag = mouse(MouseEventKind::Drag(MouseButton::Left));
    let up = mouse(MouseEventKind::Up(MouseButton::Left));
    let escape = Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let source = RefCell::new(VecDeque::from([
        hover(1),
        hover(2),
        down.clone(),
        hover(4),
        hover(1),
        drag.clone(),
        up.clone(),
        hover(5),
        hover(6),
        Event::Resize(120, 40),
        hover(7),
        hover(8),
        escape.clone(),
    ]));
    let mut events = StandaloneTerminalEvents::default();
    let mut read = || {
        events.read_with(
            || Ok(!source.borrow().is_empty()),
            || {
                source
                    .borrow_mut()
                    .pop_front()
                    .ok_or(io::ErrorKind::UnexpectedEof.into())
            },
        )
    };

    for expected in [
        hover(2),
        down,
        hover(4),
        hover(1),
        drag,
        up,
        hover(6),
        Event::Resize(120, 40),
        hover(8),
        escape,
    ] {
        assert_eq!(read().expect("ready terminal event"), expected);
    }
    assert!(source.borrow().is_empty());
}

#[test]
fn dragging_out_of_a_button_and_back_preserves_the_cancellation_boundary() {
    let events = [
        mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            5,
            5,
            KeyModifiers::NONE,
        ),
        mouse_event(
            MouseEventKind::Drag(MouseButton::Left),
            20,
            5,
            KeyModifiers::NONE,
        ),
        mouse_event(
            MouseEventKind::Drag(MouseButton::Left),
            5,
            5,
            KeyModifiers::NONE,
        ),
        mouse_event(
            MouseEventKind::Up(MouseButton::Left),
            5,
            5,
            KeyModifiers::NONE,
        ),
    ];
    let source = Rc::new(RefCell::new(VecDeque::from(events.clone())));
    assert_eq!(collect_one_test_batch(&source), events);
}

#[test]
fn mouse_coalescing_preserves_semantic_event_boundaries() {
    let source = Rc::new(RefCell::new(VecDeque::from([
        mouse_event(MouseEventKind::Moved, 1, 1, KeyModifiers::NONE),
        mouse_event(MouseEventKind::Moved, 2, 2, KeyModifiers::NONE),
        mouse_event(MouseEventKind::Moved, 3, 3, KeyModifiers::SHIFT),
        Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL)),
        mouse_event(MouseEventKind::Moved, 4, 4, KeyModifiers::NONE),
        mouse_event(MouseEventKind::Moved, 5, 5, KeyModifiers::NONE),
        mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            5,
            5,
            KeyModifiers::NONE,
        ),
        mouse_event(
            MouseEventKind::Drag(MouseButton::Left),
            6,
            6,
            KeyModifiers::NONE,
        ),
        mouse_event(
            MouseEventKind::Drag(MouseButton::Left),
            7,
            7,
            KeyModifiers::NONE,
        ),
        mouse_event(MouseEventKind::ScrollDown, 7, 7, KeyModifiers::NONE),
        mouse_event(MouseEventKind::ScrollDown, 7, 7, KeyModifiers::NONE),
        mouse_event(
            MouseEventKind::Up(MouseButton::Left),
            7,
            7,
            KeyModifiers::NONE,
        ),
        Event::Paste("preserve me".to_string()),
        Event::FocusGained,
        Event::Resize(100, 40),
        Event::Resize(120, 50),
    ])));

    let first_batch = collect_one_test_batch(&source);
    assert_eq!(
        first_batch,
        vec![
            mouse_event(MouseEventKind::Moved, 2, 2, KeyModifiers::NONE),
            mouse_event(MouseEventKind::Moved, 3, 3, KeyModifiers::SHIFT),
            Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL,)),
        ]
    );

    let second_batch = collect_one_test_batch(&source);
    assert_eq!(
        second_batch,
        vec![
            mouse_event(MouseEventKind::Moved, 5, 5, KeyModifiers::NONE),
            mouse_event(
                MouseEventKind::Down(MouseButton::Left),
                5,
                5,
                KeyModifiers::NONE,
            ),
            mouse_event(
                MouseEventKind::Drag(MouseButton::Left),
                6,
                6,
                KeyModifiers::NONE,
            ),
            mouse_event(
                MouseEventKind::Drag(MouseButton::Left),
                7,
                7,
                KeyModifiers::NONE,
            ),
            mouse_event(MouseEventKind::ScrollDown, 7, 7, KeyModifiers::NONE,),
            mouse_event(MouseEventKind::ScrollDown, 7, 7, KeyModifiers::NONE,),
            mouse_event(
                MouseEventKind::Up(MouseButton::Left),
                7,
                7,
                KeyModifiers::NONE,
            ),
            Event::Paste("preserve me".to_string()),
        ]
    );

    let third_batch = collect_one_test_batch(&source);
    assert!(source.borrow().is_empty());
    assert_eq!(
        third_batch,
        vec![Event::FocusGained, Event::Resize(120, 50),]
    );
}

#[test]
fn a_ready_key_is_dispatched_without_polling_for_more_events() {
    let polls = Cell::new(0_usize);
    let batch = collect_ready_terminal_event_batch(
        Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)),
        false,
        || {
            polls.set(polls.get() + 1);
            Ok(true)
        },
        || panic!("a key batch must not read a later event"),
    )
    .expect("key batch");

    assert_eq!(polls.get(), 0);
    assert_eq!(
        batch,
        vec![Event::Key(KeyEvent::new(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
        ))]
    );
}

#[test]
fn ready_event_drain_is_bounded_when_the_source_never_goes_idle() {
    let reads = Cell::new(0_usize);
    let batch = collect_ready_terminal_event_batch(
        mouse_event(MouseEventKind::Moved, 0, 0, KeyModifiers::NONE),
        false,
        || Ok(true),
        || {
            let next = reads.get() + 1;
            reads.set(next);
            Ok(mouse_event(
                MouseEventKind::Moved,
                (next % 200) as u16,
                (next % 80) as u16,
                KeyModifiers::NONE,
            ))
        },
    )
    .expect("bounded batch");

    assert_eq!(reads.get() + 1, MAX_READY_TERMINAL_EVENTS_PER_FRAME);
    assert_eq!(batch.len(), 1);
}

#[test]
fn child_terminal_batches_preserve_long_commands_and_paste_order() {
    let mut expected = ":echo '"
        .chars()
        .chain(std::iter::repeat_n('x', 200))
        .chain("'".chars())
        .map(|value| Event::Key(KeyEvent::new(KeyCode::Char(value), KeyModifiers::NONE)))
        .collect::<Vec<_>>();
    expected.extend([
        Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        Event::Paste("中\nwhole paste".into()),
        Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::SHIFT)),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::CONTROL)),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::ALT)),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::SUPER)),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::HYPER)),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::META)),
    ]);
    let source = RefCell::new(VecDeque::from(expected.clone()));
    let first = source.borrow_mut().pop_front().unwrap();
    let batch = collect_ready_child_terminal_event_batch(
        first,
        || Ok(!source.borrow().is_empty()),
        || Ok(source.borrow_mut().pop_front().unwrap()),
    )
    .unwrap();

    assert_eq!(batch, expected);
    assert!(source.borrow().is_empty());
}

#[test]
fn child_terminal_batches_stop_after_including_host_boundaries() {
    for boundary in [
        Event::FocusLost,
        Event::FocusGained,
        Event::Resize(90, 30),
        mouse_event(MouseEventKind::Moved, 2, 3, KeyModifiers::NONE),
        mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            2,
            3,
            KeyModifiers::NONE,
        ),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::NONE)),
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::F(8),
            KeyModifiers::NONE,
            event::KeyEventKind::Repeat,
        )),
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::F(8),
            KeyModifiers::NONE,
            event::KeyEventKind::Release,
        )),
    ] {
        let first = Event::Key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        let after = Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        let source = RefCell::new(VecDeque::from([boundary.clone(), after.clone()]));
        let batch = collect_ready_child_terminal_event_batch(
            first.clone(),
            || Ok(!source.borrow().is_empty()),
            || Ok(source.borrow_mut().pop_front().unwrap()),
        )
        .unwrap();

        assert_eq!(batch, vec![first, boundary]);
        assert_eq!(*source.borrow(), VecDeque::from([after]));
    }
}

#[test]
fn child_terminal_host_boundary_as_first_event_does_not_poll_or_read() {
    for first in [
        Event::Resize(90, 30),
        Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::NONE)),
    ] {
        let batch = collect_ready_child_terminal_event_batch(
            first.clone(),
            || panic!("a host boundary must dispatch before polling more input"),
            || panic!("a host boundary must not read keys for the next page"),
        )
        .unwrap();
        assert_eq!(batch, vec![first]);
    }
}

#[test]
fn child_terminal_batches_remain_bounded_for_continuously_ready_keys() {
    let reads = Cell::new(0);
    let polls = Cell::new(0);
    let key = Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let batch = collect_ready_child_terminal_event_batch(
        key.clone(),
        || {
            polls.set(polls.get() + 1);
            Ok(true)
        },
        || {
            reads.set(reads.get() + 1);
            Ok(key.clone())
        },
    )
    .unwrap();

    assert_eq!(batch, vec![key; MAX_READY_CHILD_TERMINAL_EVENTS_PER_FRAME]);
    assert_eq!(reads.get() + 1, MAX_READY_CHILD_TERMINAL_EVENTS_PER_FRAME);
    assert_eq!(polls.get(), reads.get());
}
