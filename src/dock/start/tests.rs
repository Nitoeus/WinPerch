//! Sample menus and what has to hold for every one of them.

use super::drag::Aim;
use super::*;

const NAMES: [(&str, &str); 8] = [
    ("Dosya Gezgini", "explorer.exe"),
    ("Not Defteri", "notepad.exe"),
    ("Kayıt Defteri", "regedit.exe"),
    ("Komut İstemi", "System32\\cmd.exe"),
    ("Karakter Eşlem", "System32\\charmap.exe"),
    ("Büyüteç", "System32\\magnify.exe"),
    ("Ekran Klavyesi", "System32\\osk.exe"),
    ("Disk Temizleme", "System32\\cleanmgr.exe"),
];

fn hit(i: usize, kind: Kind) -> Hit {
    Hit { name: NAMES[i % 8].0.into(), detail: "Uygulama".into(), target: format!("{i}"), kind, icon: crate::search::sample_icon(&format!("C:\\Windows\\{}", NAMES[i % 8].1)) }
}

/// Menu with sample programs that does not touch files on disk.
pub fn menu(n: usize, text: &str) -> Menu {
    let mut apps: Vec<Hit> = (0..n).map(|i| hit(i, Kind::App)).collect();
    apps.sort_by_key(|h| fold(&h.name));
    let file = |i: usize, name: &str, at: &str| Hit { name: name.into(), detail: at.into(), ..hit(i, Kind::File) };
    let all = Catalog {
        fresh: (0..n.min(5)).map(|i| (i * 3 % n, crate::sys::now() - i as i64 * 90_000)).collect(),
        used: Vec::new(),
        files: if n > 0 { vec![file(1, "Yıl sonu raporu.docx", "14:20"), file(2, "Bütçe.xlsx", "dün"), file(3, "Tatil fotoğrafı.jpg", "12.12.2026")] } else { Vec::new() },
        apps,
    };
    let pins = (0..n.min(9)).map(|i| if i == 2 { Pin::Folder { name: "Oyunlar".into(), apps: (10..13.min(n)).map(|i| i.to_string()).collect() } } else { Pin::App(i.to_string()) }).collect();
    let mut m = Menu { text: text.into(), hits: (0..5.min(n)).map(|i| hit(i, Kind::App)).collect(), ..Default::default() };
    (m.kept, m.pins) = (true, Pins(pins));
    m.fill(0, all);
    m
}

#[test]
fn everything_stays_inside_and_nothing_overlaps() {
    for n in [0, 1, 40, 200] {
        for (view, text) in [(View::Home, ""), (View::All, ""), (View::Folder(2), ""), (View::Pick(2), ""), (View::Pick(2), "not"), (View::Home, "not"), (View::Options, "")] {
            let mut m = menu(n, text);
            m.view = view;
            // Every view on every screen: normal first, then all sizes.
            for by in 0..28 {
                m.look.picks = [by % 3, by / 3 % 3, by / 9 % 3, 0];
                m.look.on[0] = by % 2 == 0;
                m.room = if by > 20 { 300.0 } else { 0.0 };
                // A narrow screen, stood on end.
                m.look.most = if by % 5 == 4 { 400.0 } else { f32::MAX };
                m.scroll([0.0, 137.0, 99_999.0][by % 3]);
                let (p, parts) = m.place(500.0, 700.0);
                for (i, (r, part)) in parts.iter().enumerate() {
                    assert!(r.x >= p.x && r.x + r.w <= p.x + p.w && r.y >= p.y && r.y + r.h <= p.y + p.h, "{view:?} {part:?}");
                    let over = |q: &Rect| r.x + 0.5 < q.x + q.w && q.x + 0.5 < r.x + r.w && r.y + 0.5 < q.y + q.h && q.y + 0.5 < r.y + r.h;
                    assert!(parts[i + 1..].iter().all(|q| !over(&q.0)), "{view:?} {part:?}");
                }
            }
        }
    }
}

#[test]
fn selection_stays_visible() {
    let mut m = menu(40, "");
    m.view = View::All;
    for _ in 0..30 {
        m.go(0, 1);
        assert!(m.place(500.0, 700.0).1.iter().any(|(r, x)| Some(*x) == m.picked && r.h > m.look.row() - 1.0));
    }
    let last = m.picked;
    m.go(0, 1);
    assert_eq!(m.picked, last);
    (0..99).for_each(|_| m.go(-1, 0));
    assert_eq!(m.picked, Some(Part::All(0)));
    Menu::default().go(1, 1);
}

#[test]
fn pages_lead_back_home() {
    let mut m = menu(20, "");
    assert_eq!(m.press(Part::Everything), After::Stay);
    assert_eq!(m.view, View::All);
    assert!(m.back() && m.view == View::Home);
    // The page it opens with is not left by going back, but by its button.
    m.look.picks[3] = 1;
    m.show(View::All);
    assert!(!m.back() && m.view == View::All);
    m.press(Part::Back);
    assert!(m.view == View::Home);
    m.show(View::Folder(2));
    assert!(m.hit(Part::Inside(0)).is_some());
    assert!(m.back() && m.view == View::Home && !m.back());
    assert_eq!(m.press(Part::Pin(0)), After::Open { target: "0".into(), app: true });
    assert_eq!(m.press(Part::File(0)), After::Open { target: "1".into(), app: false });
    m.hits = vec![Hit { target: "36".into(), ..hit(0, Kind::Answer) }];
    assert_eq!(m.press(Part::Hit(0)), After::Copy("36".into()));
}

/// Typed and entered before the answer: it opens as soon as that is there.
#[test]
fn enter_waits_for_its_answer() {
    let mut m = menu(20, "");
    m.asked(1);
    m.write(Some('n'));
    m.asked(2);
    assert_eq!(m.enter(true), None);
    assert!(!m.found(1, vec![hit(3, Kind::App)], false) && !m.found(2, Vec::new(), true));
    assert!(m.found(2, vec![hit(4, Kind::File), hit(5, Kind::App)], false));
    assert_eq!((m.chosen(), m.entered(), m.entered()), (Some(Part::Hit(0)), Some(true), None));
    // Seen and then a fuller answer: Enter opens what was on top when it was read.
    m.asked(3);
    assert!(!m.found(3, vec![hit(5, Kind::App)], true) && !m.found(3, vec![hit(4, Kind::File), hit(5, Kind::App)], false));
    assert_eq!(m.enter(false), Some(Part::Hit(1)));
    // Nothing found: nothing to open.
    m.asked(4);
    m.picked = None;
    assert!(!m.found(4, Vec::new(), false) && m.enter(false).is_none());
}

/// However the page for adding programs is left, their twins outside go and the folder keeps its name.
#[test]
fn a_folder_stays_the_same_when_its_neighbours_go() {
    for leave in [Part::Back, Part::Options, Part::AddApps] {
        let mut m = menu(20, "");
        m.show(View::Folder(2));
        m.press(Part::AddApps);
        m.pins.toggle(2, "0");
        m.pins.toggle(2, "1");
        m.press(leave);
        assert_eq!((m.pins.name(0), m.pins.apps(0).len()), ("Oyunlar", 5));
        assert!(leave != Part::AddApps || m.view == View::Folder(0));
    }
    // A new folder for a program picked by right click is named itself, not the one being filled.
    let mut m = menu(20, "");
    m.show(View::Pick(2));
    let f = m.make_folder();
    m.put_into(f, "0");
    assert!(m.view == View::Pick(1));
    m.show(View::Folder(m.pins.0.len() - 1));
    m.start_naming();
    m.write(Some('X'));
    assert_eq!((m.pins.name(1), m.pins.name(m.pins.0.len() - 1)), ("Oyunlar", "X"));
    m.show(View::Pick(1));
    m.unpin("1");
    assert!(m.view == View::Pick(0) && m.pins.name(0) == "Oyunlar");
}

#[test]
fn typing_replaces_the_old_name_first() {
    let mut m = menu(20, "");
    m.show(View::Folder(2));
    m.start_naming();
    for c in "Ofis!".chars() {
        m.write(Some(c));
    }
    m.write(None);
    assert_eq!((m.pins.name(2), &*m.text), ("Ofis", ""));
    m.naming = false;
    assert!(m.write(Some('a')) && &*m.text == "a");
}

#[test]
fn copied_text_is_written_as_if_typed() {
    let mut m = menu(20, "");
    assert!(m.paste("no\tt") && &*m.text == "not");
    assert!(!m.paste("") && !m.paste("\t"));
    m.show(View::Folder(2));
    m.start_naming();
    assert!(!m.paste("Ofis") && m.pins.name(2) == "Ofis" && m.text.is_empty());
}

#[test]
fn arrows_move_in_the_text_and_otherwise_among_items() {
    let mut m = menu(20, "");
    assert_eq!(m.caret_key(VK_LEFT, false), None);
    for c in "nt".chars() {
        m.write(Some(c));
    }
    assert_eq!(m.caret_key(VK_LEFT, false), Some(false));
    assert!(m.write(Some('o')) && &*m.text == "not");
    assert_eq!((m.caret_key(VK_DELETE, false), &*m.text), (Some(true), "no"));
    // The first key on a selected name keeps it and only moves the caret.
    m.show(View::Folder(2));
    m.start_naming();
    assert_eq!(m.caret_key(VK_LEFT, false), Some(false));
    m.write(Some('!'));
    assert_eq!(m.pins.name(2), "Oyunla!r");
}

#[test]
fn where_a_program_is_dropped_decides_what_happens() {
    let m = menu(20, "");
    let r = m.blocks().0.into_iter().find(|b| matches!(b.what, What::Part(Part::Pin(4)))).unwrap().r;
    let at = |part, k: f32| m.aim(part, r.x + r.w * k, r.y + 20.0);
    assert_eq!((at(Part::Pin(0), 0.1), at(Part::Pin(0), 0.5), at(Part::Pin(0), 0.9)), (Aim::Before(4), Aim::Into(4), Aim::Before(5)));
    assert_eq!(m.aim(Part::Pin(0), m.look.inner() - 10.0, m.look.cell_h() + 20.0), Aim::Before(usize::MAX));
    // A folder does not go into another.
    assert_eq!((at(Part::Pin(2), 0.5), at(Part::Pin(4), 0.5)), (Aim::Before(5), Aim::Nothing));
}

#[test]
fn a_program_leaves_its_folder_over_the_back_button() {
    let mut m = menu(20, "");
    m.show(View::Folder(2));
    let (p, parts) = m.place(500.0, 700.0);
    let back = parts.iter().find(|x| x.1 == Part::Back).unwrap().0;
    m.drag_to(Part::Inside(0), back.x + 5.0, back.y + 5.0, p);
    m.drop_drag();
    assert_eq!((m.pins.apps(2).len(), m.dragging()), (2, false));
}

/// Results take the place of the title, and the menu keeps its size while it is typed.
#[test]
fn searching_leaves_no_empty_line() {
    let (home, search) = (menu(40, ""), menu(40, "not"));
    let (p, q) = (home.place(500.0, 700.0).0, search.place(500.0, 700.0).0);
    assert_eq!((p.x, p.y, p.w, p.h), (q.x, q.y, q.w, q.h));
    let (typed, below, usual) = (search.search_box(q).0, search.body(q), home.body(p));
    assert!(below.y - typed.y - typed.h <= 12.0 && below.y + below.h == usual.y + usual.h);
}

#[test]
fn recent_items_stand_in_equal_cards() {
    let cards = |m: &Menu| m.blocks().0.into_iter().filter(|b| matches!(b.what, What::Card)).map(|b| b.r).collect::<Vec<Rect>>();
    let mut m = menu(40, "");
    let two = cards(&m);
    assert!(two.len() == 2 && (two[0].y, two[0].w, two[0].h) == (two[1].y, two[1].w, two[1].h) && two[0].x + two[0].w < two[1].x);
    // All of it is seen without scrolling.
    m.scroll(99.0);
    assert_eq!(m.top, 0.0);
    // Alone it takes the whole width, and a narrow menu has them one below the other.
    m.press(Part::Switch(1));
    assert_eq!(cards(&m).iter().map(|r| r.w).collect::<Vec<_>>(), [m.look.inner()]);
    m.press(Part::Switch(1));
    m.look.most = 400.0;
    let two = cards(&m);
    assert!(two.len() == 2 && two[0].w == 400.0 && two[0].y + two[0].h <= two[1].y);
}

#[test]
fn choices_change_the_menu_at_once() {
    let mut m = menu(40, "");
    let size = |m: &Menu| m.place(500.0, 700.0).0;
    let usual = size(&m);
    assert_eq!((usual.w, usual.h, usual.y), (584.0, HEIGHT, 700.0 - HEIGHT));
    m.press(Part::Options);
    for (row, to) in [(0, 2), (1, 2), (2, 2)] {
        m.press(Part::Choice(row, to));
    }
    assert_eq!((m.pixels(1.0), m.pixels(1.3), m.pixels(3.0), Menu::default().pixels(1.3)), (48, 64, 256, 48));
    assert!(size(&m).w > usual.w && size(&m).h == MOST && m.look.columns() == 6);
    m.room = 500.0;
    assert_eq!(size(&m).h, 500.0);
    let has = |m: &Menu, p: Part| m.place(500.0, 700.0).1.iter().any(|x| x.1 == p);
    assert!(has(&m, Part::Place(0)));
    m.press(Part::Switch(3));
    m.press(Part::Switch(1));
    assert!(!has(&m, Part::Place(0)));
    m.press(Part::Back);
    assert!(m.blocks().0.iter().all(|b| !matches!(b.what, What::Part(Part::Fresh(_)))));
    m.press(Part::Reset);
    assert_eq!(m.look, Look::default());
}

#[test]
fn power_asks_what_to_do() {
    assert_eq!(menu(5, "").press(Part::Power), After::Power);
}
