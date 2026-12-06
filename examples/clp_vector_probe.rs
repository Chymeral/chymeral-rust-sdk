use chymeral_rust_sdk::{
    Capability, Client, Event, ImageContactShape, ImageUpload, NodeChanges, NodeHandle, NodeInput,
    NodeProperties, NodePropertiesPatch, NodeVisual, Notification, PathPaint, PathSegment,
    SceneBatch, SceneEvent, SceneLayer, StrokeCap, StrokeJoin, StrokeStyle, Subscription,
    TextNodeProperties,
};

fn circle(r: f32) -> Vec<PathSegment> {
    use PathSegment::{Close, Cubic, Move};
    let k = r * 0.5522848;
    vec![
        Move { to: [r, 0.] },
        Cubic {
            c1: [r, k],
            c2: [k, r],
            to: [0., r],
        },
        Cubic {
            c1: [-k, r],
            c2: [-r, k],
            to: [-r, 0.],
        },
        Cubic {
            c1: [-r, -k],
            c2: [-k, -r],
            to: [0., -r],
        },
        Cubic {
            c1: [k, -r],
            c2: [r, -k],
            to: [r, 0.],
        },
        Close,
    ]
}

fn check_pair(
    client: &mut Client,
    a: &NodeHandle,
    b: &NodeHandle,
    expected: bool,
) -> chymeral_rust_sdk::Result<()> {
    for (source, target) in [(a, b), (b, a)] {
        assert_eq!(
            client.get_overlaps(source)?.contains(target),
            expected,
            "overlap {source:?} → {target:?}"
        );
    }
    Ok(())
}

fn move_to(
    client: &mut Client,
    node: &NodeHandle,
    x: f64,
    y: f64,
) -> chymeral_rust_sdk::Result<()> {
    client.set_node(
        node,
        NodeChanges {
            properties: Some(NodePropertiesPatch {
                x: Some(x),
                y: Some(y),
                ..Default::default()
            }),
            ..Default::default()
        },
    )?;
    Ok(())
}

fn check_overlaps(
    client: &mut Client,
    ring: &NodeHandle,
    curve: &NodeHandle,
) -> Result<(), Box<dyn std::error::Error>> {
    for node in [ring, curve] {
        client.set_node(
            node,
            NodeChanges {
                properties: Some(NodePropertiesPatch {
                    overlap_enabled: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )?;
    }
    let rect = client
        .create_node(
            None,
            Some(SceneLayer::Overlay),
            NodeInput::Rectangle {
                properties: NodeProperties {
                    overlap_enabled: true,
                    ..NodeProperties::new(139., 139., 2., 2.)
                },
                color: [255; 4],
            },
        )?
        .node;
    assert!(!client.is_overlapping(&rect)?);
    move_to(client, &rect, 205., 139.)?;
    check_pair(client, ring, &rect, false)?; // Only the ring's outer edge touches.
    move_to(client, &rect, 190., 139.)?;
    check_pair(client, ring, &rect, true)?;
    let image = client.upload_image(ImageUpload::Rgba8 {
        width: 2,
        height: 1,
        pixels: &[255, 255, 255, 128, 255, 255, 255, 127],
    })?;
    let mask = client
        .create_node(
            None,
            Some(SceneLayer::Overlay),
            NodeInput::Image {
                properties: NodeProperties {
                    overlap_enabled: true,
                    ..NodeProperties::new(140., 139., 60., 2.)
                },
                image: image.clone(),
                opacity: 1.,
                contact_shape: ImageContactShape::Alpha { threshold: 128 },
            },
        )?
        .node;
    // The first texel fits in the hole. Only the below-threshold texel covers the band.
    check_pair(client, ring, &mask, false)?;
    check_pair(client, &rect, &mask, false)?;
    move_to(client, &mask, 170., 139.)?;
    check_pair(client, ring, &mask, true)?;
    check_pair(client, &rect, &mask, true)?;
    move_to(client, &rect, 324., 159.)?;
    check_pair(client, curve, &rect, false)?;
    move_to(client, &rect, 324., 139.)?;
    check_pair(client, curve, &rect, true)?;
    move_to(client, &mask, 280., 139.)?;
    check_pair(client, curve, &mask, false)?;
    move_to(client, &mask, 310., 139.)?;
    check_pair(client, curve, &mask, true)?;
    client.remove_node(&mask)?;
    client.remove_image(&image)?;
    client.remove_node(&rect)?;

    client.set_node(
        curve,
        NodeChanges {
            properties: Some(NodePropertiesPatch {
                x: Some(140.),
                y: Some(140.),
                ..Default::default()
            }),
            visual: Some(NodeVisual::Path {
                segments: Some(vec![
                    PathSegment::Move { to: [-12., 0.] },
                    PathSegment::Cubic {
                        c1: [-6., -8.],
                        c2: [6., 8.],
                        to: [12., 0.],
                    },
                ]),
                paint: Some(PathPaint::Stroke {
                    width: 4.,
                    color: [255, 177, 65, 255],
                }),
            }),
            ..Default::default()
        },
    )?;
    check_pair(client, ring, curve, false)?;
    move_to(client, curve, 183., 140.)?;
    check_pair(client, ring, curve, true)?;
    assert!(client.is_overlapping(curve)?);
    move_to(client, curve, 140., 140.)?;
    check_pair(client, ring, curve, false)?;
    assert!(!client.is_overlapping(curve)?);

    let mut entered = false;
    loop {
        let (first, second, enter) = match client.next_notification()? {
            Notification::Event(Event::Scene {
                event: SceneEvent::OverlapEnter { first, second },
            }) => (first, second, true),
            Notification::Event(Event::Scene {
                event: SceneEvent::OverlapLeave { first, second },
            }) => (first, second, false),
            Notification::Closing(_) | Notification::Closed(_) => {
                return Err("session closed before overlap transitions".into());
            }
            _ => continue,
        };
        if (&first == ring && &second == curve) || (&first == curve && &second == ring) {
            assert_ne!(entered, enter, "unexpected ring/curve transition");
            if !enter {
                break;
            }
            entered = true;
        }
    }
    Ok(())
}

fn open_curve() -> Vec<PathSegment> {
    vec![
        PathSegment::Move { to: [0., 0.] },
        PathSegment::Cubic {
            c1: [45., -110.],
            c2: [95., 110.],
            to: [150., 0.],
        },
    ]
}

fn stroke(style: StrokeStyle) -> PathPaint {
    PathPaint::StyledStroke {
        color: [255, 177, 65, 255],
        width: 20.,
        style,
    }
}

fn restyle(
    client: &mut Client,
    node: &NodeHandle,
    style: StrokeStyle,
) -> chymeral_rust_sdk::Result<()> {
    client.set_node(
        node,
        NodeChanges {
            visual: Some(NodeVisual::Path {
                segments: None,
                paint: Some(stroke(style)),
            }),
            ..Default::default()
        },
    )?;
    Ok(())
}

fn sample_stroke(
    client: &mut Client,
    path: &NodeHandle,
    marker: &NodeHandle,
    samples: &[(f64, f64, bool)],
) -> chymeral_rust_sdk::Result<()> {
    for &(x, y, expected) in samples {
        move_to(client, marker, x - 0.25, y - 0.25)?;
        assert_eq!(
            client.get_overlaps(marker)?.contains(path),
            expected,
            "stroke sample at ({x}, {y})"
        );
    }
    Ok(())
}

fn check_stroke_styles(client: &mut Client) -> chymeral_rust_sdk::Result<()> {
    let layer = Some(SceneLayer::Overlay);
    let placed = |x, y| TextNodeProperties {
        overlap_enabled: true,
        ..TextNodeProperties::new(x, y)
    };
    let caps = |start_cap, end_cap| StrokeStyle {
        start_cap,
        end_cap,
        ..Default::default()
    };
    let curve = client
        .create_node(
            None,
            layer,
            NodeInput::Path {
                properties: placed(250., 140.),
                segments: open_curve(),
                paint: stroke(caps(StrokeCap::Square, StrokeCap::Butt)),
            },
        )?
        .node;
    let marker = client
        .create_node(
            None,
            layer,
            NodeInput::Rectangle {
                properties: NodeProperties {
                    overlap_enabled: true,
                    input_passthrough: true,
                    ..NodeProperties::new(0., 0., 0.5, 0.5)
                },
                color: [255; 4],
            },
        )?
        .node;
    // At each end, the axial sample distinguishes butt from round. The diagonal sample only hits square.
    let cap_samples = |a, b, c, d| {
        [
            (247., 147., a),
            (254., 151., b),
            (403., 133., c),
            (411., 136., d),
        ]
    };
    sample_stroke(
        client,
        &curve,
        &marker,
        &cap_samples(true, true, false, false),
    )?;
    restyle(client, &curve, caps(StrokeCap::Round, StrokeCap::Square))?;
    sample_stroke(
        client,
        &curve,
        &marker,
        &cap_samples(true, false, true, true),
    )?;
    restyle(client, &curve, caps(StrokeCap::Butt, StrokeCap::Round))?;
    sample_stroke(
        client,
        &curve,
        &marker,
        &cap_samples(false, false, true, false),
    )?;

    let corner = client
        .create_node(
            None,
            layer,
            NodeInput::Path {
                properties: placed(100., 140.),
                segments: vec![
                    PathSegment::Move { to: [0., 80.] },
                    PathSegment::Line { to: [20., 0.] },
                    PathSegment::Line { to: [40., 80.] },
                ],
                paint: stroke(StrokeStyle::default()),
            },
        )?
        .node;
    // The outer tip is about 41.2 units from the vertex for this 20-unit stroke.
    let tip_samples = |near, far| [(120., 133., near), (120., 110., far)];
    sample_stroke(client, &corner, &marker, &tip_samples(true, true))?;
    for (join, miter_limit, near, far) in [
        (StrokeJoin::Miter, 2., false, false),
        (StrokeJoin::Miter, 2.1, true, true),
        (StrokeJoin::Round, 4., true, false),
        (StrokeJoin::Bevel, 4., false, false),
    ] {
        restyle(
            client,
            &corner,
            StrokeStyle {
                join,
                miter_limit,
                ..Default::default()
            },
        )?;
        sample_stroke(client, &corner, &marker, &tip_samples(near, far))?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|arg| arg == "--stroke-styles") {
        let mut client = Client::connect_from_env(
            [
                Capability::Scene,
                Capability::VectorPath,
                Capability::Overlap,
            ]
            .into_iter()
            .collect(),
        )?;
        check_stroke_styles(&mut client)?;
        client.close()?;
        println!("Open curve caps, corner joins and miter cutoff passed");
        return Ok(());
    }
    let batched = std::env::args().any(|arg| arg == "--scene-batch");
    let overlap = std::env::args().any(|arg| arg == "--overlap");
    let mut requested = vec![Capability::Scene, Capability::Input, Capability::VectorPath];
    if batched {
        requested.push(Capability::SceneBatch);
    }
    if overlap {
        requested.extend([Capability::Images, Capability::Overlap]);
    }
    let mut client = Client::connect_from_env(requested.into_iter().collect())?;
    client.subscribe([Subscription::RawInput])?;
    let layer = Some(SceneLayer::Overlay);
    let back = client
        .create_node(
            None,
            layer,
            NodeInput::Rectangle {
                properties: NodeProperties::new(40., 40., 420., 200.),
                color: [32, 42, 58, 255],
            },
        )?
        .node;
    let mut segments = circle(65.);
    segments.extend(circle(35.));
    let ring = client
        .create_node(
            None,
            layer,
            NodeInput::Path {
                properties: TextNodeProperties::new(140., 140.),
                segments,
                paint: PathPaint::Fill {
                    color: [38, 211, 176, 255],
                },
            },
        )?
        .node;
    let curve = client
        .create_node(
            None,
            layer,
            NodeInput::Path {
                properties: TextNodeProperties::new(250., 140.),
                segments: open_curve(),
                paint: PathPaint::Stroke {
                    width: 12.,
                    color: [255, 177, 65, 255],
                },
            },
        )?
        .node;
    if overlap {
        check_overlaps(&mut client, &ring, &curve)?;
        client.close()?;
        println!("Precise path, rectangle and alpha-image overlaps passed");
        return Ok(());
    }
    println!(
        "Click inside the hole, then on the ring to reshape and recolor both paths. Click the updated blue curve to finish."
    );
    loop {
        match client.next_notification()? {
            Notification::Event(Event::Scene {
                event: SceneEvent::PointerPress { target, .. },
            }) => {
                if target == back {
                    println!("Background received the click");
                }
                if target == ring {
                    let origin = NodePropertiesPatch {
                        x: Some(165.),
                        ..Default::default()
                    };
                    let mut segments = circle(75.);
                    segments.extend(circle(18.));
                    let paint = PathPaint::Fill {
                        color: [223, 80, 108, 255],
                    };
                    let curve_change = NodeChanges {
                        visual: Some(NodeVisual::Path {
                            segments: Some(vec![
                                PathSegment::Move { to: [0., 35.] },
                                PathSegment::Cubic {
                                    c1: [45., -75.],
                                    c2: [95., 145.],
                                    to: [150., 35.],
                                },
                            ]),
                            paint: Some(PathPaint::Stroke {
                                width: 24.,
                                color: [85, 160, 255, 255],
                            }),
                        }),
                        ..Default::default()
                    };
                    if batched {
                        let ring_change = NodeChanges {
                            properties: Some(origin),
                            visual: Some(NodeVisual::Path {
                                segments: Some(segments),
                                paint: Some(paint),
                            }),
                            ..Default::default()
                        };
                        client.apply_scene_batch(
                            SceneBatch::new()
                                .set_node(&ring, ring_change.into())
                                .set_node(&curve, curve_change.into()),
                        )?;
                    } else {
                        client.set_node(
                            &ring,
                            NodeChanges {
                                properties: Some(origin),
                                ..Default::default()
                            },
                        )?;
                        client.set_node(
                            &ring,
                            NodeChanges {
                                visual: Some(NodeVisual::Path {
                                    segments: Some(segments),
                                    paint: None,
                                }),
                                ..Default::default()
                            },
                        )?;
                        client.set_node(
                            &ring,
                            NodeChanges {
                                visual: Some(NodeVisual::Path {
                                    segments: None,
                                    paint: Some(paint),
                                }),
                                ..Default::default()
                            },
                        )?;
                        client.set_node(&curve, curve_change)?;
                    }
                    println!("Updated the ring and curve");
                }
                if target == curve {
                    println!("Curve received the click");
                    break;
                }
            }
            Notification::Closed(_) | Notification::Closing(_) => return Ok(()),
            _ => {}
        }
    }
    client.close()?;
    Ok(())
}
