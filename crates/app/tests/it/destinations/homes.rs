//! What a line says, and the order of lines, private ones among them.

use super::*;

/// A home's line, with this name and no more.
fn home(system_id: u32, system_name: &str) -> Destination {
    Destination {
        system_id,
        system_name: system_name.into(),
        label: None,
        on_map: true,
        home: true,
        map_wide: false,
        private: false,
        is_start: false,
        main: None,
        doubtful: None,
    }
}

#[tokio::test]
async fn each_home_says_how_far_it_is_and_through_which_space() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let map = map(&shell, "Chain", &[J123555, TAMA, DELVE_STAGING]).await;
    // J105443 leads to the C2, to high-sec next to Tama, and to null-sec.
    for to in [J123555, NOURVUKAIKEN, DELVE_STAGING] {
        shell.connect(map.clone(), J105443, to).await.unwrap();
    }
    let label = Some("Staging".to_owned());
    (shell.set_label(map.clone(), J123555, label.clone()))
        .await
        .unwrap();

    shell
        .select_system(map.clone(), Some(J105443))
        .await
        .unwrap();

    let expected = Destinations {
        map_id: Some(map),
        start: Some(RouteStart {
            system_id: J105443,
            system_name: "J105443".into(),
            character: None,
        }),
        preference: RoutePreference::Shorter,
        may_edit_map_wide: true,
        list: vec![
            Destination {
                main: Some(RouteCounts {
                    jumps: 1,
                    null_sec: 1,
                    ..RouteCounts::default()
                }),
                ..home(DELVE_STAGING, "1DQ1-A")
            },
            Destination {
                label,
                main: Some(RouteCounts {
                    jumps: 1,
                    j_space: 1,
                    ..RouteCounts::default()
                }),
                ..home(J123555, "J123555")
            },
            Destination {
                main: Some(RouteCounts {
                    jumps: 2,
                    high_sec: 1,
                    low_sec: 1,
                    ..RouteCounts::default()
                }),
                ..home(TAMA, "Tama")
            },
        ],
        picked: None,
    };
    pushed(&shell, "each home's line", |d| *d == expected).await;
    assert_eq!(shell.get_destinations(), expected);
    shell.shutdown().await;
}

// 48, without the lines that only map-wide destinations bring.
#[tokio::test]
async fn the_closest_comes_first_then_what_only_a_doubtful_connection_leads_to() {
    let world = World::new().await;
    let shell = world.open("a").await;
    let homes = [
        J150625, J105443, PERIMETER, J111613, AMARR, JITA, J123555, MAURASI,
    ];
    let map = map(&shell, "Chain", &homes).await;
    // Neither is on the map. Nothing leads to the second.
    for private in [NEW_CALDARI, J214534] {
        shell.add_private_destination(private).await.unwrap();
    }
    for (a, b) in [(JITA, AMARR), (JITA, J123555), (J123555, J105443)] {
        shell.connect(map.clone(), a, b).await.unwrap();
    }
    for to in [AMARR, J123555] {
        let hole = connection(JITA, to);
        (shell.report_mass(map.clone(), hole, MassState::Critical))
            .await
            .unwrap();
    }

    shell.select_system(map, Some(JITA)).await.unwrap();

    let expected = [
        ("Jita", Some(0), None),
        ("Maurasi", Some(1), None),
        ("New Caldari", Some(1), None),
        ("Perimeter", Some(1), None),
        ("Amarr", Some(11), Some(1)),
        ("J123555", None, Some(1)),
        ("J105443", None, Some(2)),
        ("J111613", None, None),
        ("J150625", None, None),
        ("J214534", None, None),
    ];
    let shown = pushed(&shell, "the order", |d| lines(d) == expected).await;
    let here: Vec<u32> = (shown.list.iter())
        .filter(|line| line.is_start)
        .map(|line| line.system_id)
        .collect();
    assert_eq!(here, [JITA]);
    shell.shutdown().await;
}
