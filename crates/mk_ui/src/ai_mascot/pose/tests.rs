use super::*;
use key::*;

const STATES: [AiMascotState; 8] = AiMascotState::ALL;
const DT: f32 = 1.0 / 60.0;

fn anim(character: AiMascotCharacter, state: AiMascotState) -> Anim {
    Anim::new(character, state, 0.0, AnimOptions::default())
}

fn run(anim: &mut Anim, frames: usize) {
    for _ in 0..frames {
        anim.tick(DT, false);
    }
}

fn finite(v: f32) -> bool {
    v.is_finite()
}

fn scene_is_finite(scene: &Scene) -> bool {
    let point_ok = |p: &PointF| finite(p.x) && finite(p.y);
    scene
        .body
        .as_ref()
        .is_none_or(|c| point_ok(&c.start) && c.curves.iter().flatten().all(point_ok))
        && scene
            .eyes
            .iter()
            .chain(scene.mouth.iter())
            .all(|c| point_ok(&c.start) && c.curves.iter().flatten().all(point_ok))
        && scene
            .volumes
            .iter()
            .all(|r| finite(r.cx) && finite(r.cy) && finite(r.rx) && finite(r.ry) && finite(r.peak))
        && scene
            .dots
            .iter()
            .all(|d| finite(d.cx) && finite(d.cy) && finite(d.rx) && finite(d.ry))
        && scene
            .motes
            .iter()
            .all(|(x, y, r, a)| finite(*x) && finite(*y) && finite(*r) && finite(*a))
        && finite(scene.body_opacity)
        && finite(scene.features_opacity)
        && finite(scene.alert)
        && finite(scene.dim)
        && scene.halo.3.is_finite()
}

#[test]
fn the_spring_constants_are_the_web_ones() {
    assert_eq!(AI_MASCOT_JELLY_SPRING, (230.0, 12.0));
    assert_eq!(AI_MASCOT_JELLY_BODY_SPRING, (160.0, 14.0));
    assert_eq!(AI_MASCOT_JELLY_FACE_SPRING, (420.0, 34.0));
    assert_eq!(AI_MASCOT_JELLY_LIPS_SPRING, (520.0, 42.0));
    assert_eq!(AI_MASCOT_JELLY_EYES_SPRING, (210.0, 25.0));
    assert_eq!(AI_MASCOT_JELLY_LIGHT_SPRING, (60.0, 14.0));
    assert_eq!(AI_MASCOT_BLOB_JELLY_SPRING, (260.0, 17.0));
    assert_eq!(AI_MASCOT_BLOB_BODY_SPRING, (170.0, 16.0));
    assert_eq!(AI_MASCOT_BLOB_EARS_SPRING, (130.0, 9.0));
    assert_eq!(AI_MASCOT_BLOB_FACE_SPRING, (420.0, 34.0));
    assert_eq!(AI_MASCOT_BLOB_LIPS_SPRING, (520.0, 42.0));
    assert_eq!(AI_MASCOT_BLOB_EYES_SPRING, (210.0, 25.0));
    assert_eq!(AI_MASCOT_BLOB_LIGHT_SPRING, (64.0, 15.0));
    assert_eq!(AI_MASCOT_JUMP, 190.0);
    assert_eq!(AI_MASCOT_GRAVITY, 1100.0);
    assert_eq!(AI_MASCOT_WINDUP, 0.1);
    assert_eq!(AI_MASCOT_MELT_K, 72.0);
    assert!((AI_MASCOT_MELT_C - 2.0 * 72.0_f32.sqrt()).abs() < 1e-5);
    assert_eq!(
        (
            AI_MASCOT_RING_POINTS,
            AI_MASCOT_RING_K,
            AI_MASCOT_RING_C,
            AI_MASCOT_RING_S,
            AI_MASCOT_RING_LIMIT
        ),
        (32, 300.0, 3.4, 900.0, 11.0)
    );
    assert_eq!(
        (
            AI_MASCOT_DOT_R,
            AI_MASCOT_DOT_GAP,
            AI_MASCOT_DOT_Y,
            AI_MASCOT_DOT_HOP,
            AI_MASCOT_DOT_RATE
        ),
        (11.5, 30.0, 70.0, 15.0, 1.15)
    );
    assert_eq!(
        (AI_MASCOT_MOTES, AI_MASCOT_SPARKS, AI_MASCOT_RINGS),
        (8, 8, 3)
    );
}

#[test]
fn the_looks_are_the_web_poses() {
    let idle = jelly_look(AiMascotState::Idle);
    assert_eq!(idle[EYE_W], 4.5);
    assert_eq!(idle[MOUTH_W], 3.4);
    assert_eq!((idle[BREATH], idle[TEMPO]), (0.02, 0.22));
    let listening = jelly_look(AiMascotState::Listening);
    assert_eq!((listening[EYE_W], listening[EYE_TOP]), (5.1, 10.0));
    let happy = jelly_look(AiMascotState::Happy);
    assert_eq!((happy[EYE_BOT], happy[MOUTH_BOT]), (-3.4, 6.4));
    let error = jelly_look(AiMascotState::Error);
    assert_eq!(
        (error[EYE_TILT], error[BROW], error[ALERT]),
        (15.0, 1.0, 0.58)
    );
    let sleeping = jelly_look(AiMascotState::Sleeping);
    assert_eq!((sleeping[STRETCH], sleeping[DIM]), (-0.12, 0.22));
    let blob = blob_look(AiMascotState::Idle);
    assert_eq!((blob[EYE_W], blob[MOUTH_W], blob[SHEEN]), (5.2, 3.1, 0.22));
    let blob_happy = blob_look(AiMascotState::Happy);
    assert_eq!((blob_happy[EAR_UP], blob_happy[MOUTH_BOT]), (0.8, 6.2));
}

#[test]
fn the_ring_keeps_its_volume_and_stays_within_the_limit() {
    let mut jelly = anim(AiMascotCharacter::Jelly, AiMascotState::Idle);
    jelly.settle();
    jelly.poke(-FRAC_PI_2);
    for frame in 0..600 {
        jelly.tick(DT, false);
        let sum: f32 = jelly.u.iter().sum();
        assert!(
            sum.abs() < 1e-3,
            "ring lost its volume at frame {frame}: {sum}"
        );
        assert!(
            jelly
                .u
                .iter()
                .all(|u| u.abs() <= AI_MASCOT_RING_LIMIT + 1e-3),
            "ring left the clamp at frame {frame}"
        );
    }
    // A violent sequence of dents keeps it exact too.
    for i in 0..40 {
        jelly.dent(-FRAC_PI_2 + i as f32 * 0.1, 400.0, 2.0);
        jelly.tick(DT, false);
        assert!(jelly.u.iter().sum::<f32>().abs() < 1e-3);
    }
}

#[test]
fn every_state_reaches_every_other_from_where_it_is() {
    for character in AiMascotCharacter::ALL {
        for from in STATES {
            for to in STATES {
                let mut mascot = Anim::new(character, from, 0.35, AnimOptions::default());
                // Let it be mid-life, with the springs moving, before retargeting.
                run(&mut mascot, 45);
                let before = mascot.pose[EYE_W];
                mascot.set_state(to);
                run(&mut mascot, 1);
                assert!(
                    (mascot.pose[EYE_W] - before).abs() < 1.0,
                    "{} {from:?}->{to:?} jumped: {} -> {}",
                    character.slug(),
                    before,
                    mascot.pose[EYE_W]
                );
                // And it reaches the new mood's pose instead of sticking.
                run(&mut mascot, 700);
                let expected = look_of(character, to)[EYE_W];
                assert!(
                    (mascot.pose[EYE_W] - expected).abs() < 0.35,
                    "{} {from:?}->{to:?} ended at {} instead of {expected}",
                    character.slug(),
                    mascot.pose[EYE_W]
                );
                let scene = mascot.scene(false);
                assert!(
                    scene_is_finite(&scene),
                    "{} {from:?}->{to:?} scene",
                    character.slug()
                );
            }
        }
    }
}

#[test]
fn each_state_has_its_own_face_and_silhouette() {
    for character in AiMascotCharacter::ALL {
        let mut faces = std::collections::HashSet::new();
        for state in STATES {
            let mut mascot = anim(character, state);
            mascot.settle();
            let scene = mascot.scene(true);
            let eye = scene.eyes[0].start;
            let mouth = scene.mouth.as_ref().unwrap().start;
            let body = scene.body.as_ref().unwrap().start;
            let key = format!(
                "{:.2},{:.2}|{:.2},{:.2}|{:.2},{:.2}",
                eye.x, eye.y, mouth.x, mouth.y, body.x, body.y
            );
            faces.insert(key);
        }
        assert_eq!(faces.len(), STATES.len(), "{}", character.slug());
    }
}

#[test]
fn happy_hops_off_the_ground_and_lands() {
    let mut jelly = anim(AiMascotCharacter::Jelly, AiMascotState::Idle);
    jelly.settle();
    run(&mut jelly, 5);
    jelly.set_state(AiMascotState::Happy);
    let mut peak = 0.0_f32;
    for _ in 0..90 {
        jelly.tick(DT, false);
        peak = peak.max(jelly.lift);
    }
    assert!(peak > 4.0, "it did not hop: {peak}");
    run(&mut jelly, 300);
    assert_eq!(jelly.lift, 0.0);
}

#[test]
fn typing_melts_into_three_beads_and_back() {
    for character in AiMascotCharacter::ALL {
        let mut mascot = anim(character, AiMascotState::Idle);
        mascot.settle();
        mascot.set_state(AiMascotState::Typing);
        let mut distinct_heights = false;
        let mut last: Option<f32> = None;
        for _ in 0..420 {
            mascot.tick(DT, false);
            let scene = mascot.scene(false);
            if scene.dots.len() == 3 {
                let cy = scene.dots[1].cy;
                if let Some(prev) = last
                    && (cy - prev).abs() > 0.5
                {
                    distinct_heights = true;
                }
                last = Some(cy);
            }
        }
        let scene = mascot.scene(false);
        assert!(
            scene.body_opacity < 0.02,
            "{} body did not melt",
            character.slug()
        );
        assert_eq!(scene.dots.len(), 3);
        assert!(scene.dots.iter().all(|dot| dot.rx > 8.0 && dot.ry > 8.0));
        let beads = if character == AiMascotCharacter::Jelly {
            3
        } else {
            0
        };
        assert_eq!(scene.beads.len(), beads);
        assert!(
            distinct_heights,
            "{} the beads did not bounce",
            character.slug()
        );

        mascot.set_state(AiMascotState::Idle);
        run(&mut mascot, 420);
        let scene = mascot.scene(false);
        assert!(scene.body_opacity > 0.98);
        assert!(scene.dots.iter().all(|dot| dot.rx < 0.1));
    }
}

#[test]
fn speaking_follows_the_level_and_listening_swells() {
    let mut speaking = anim(AiMascotCharacter::Jelly, AiMascotState::Speaking);
    speaking.set_level(0.01);
    run(&mut speaking, 60);
    // The web's `height()` of a lens sums the two bulges (top and bottom control points).
    let closed = speaking.pose[MOUTH_BOT] + speaking.pose[MOUTH_TOP];
    speaking.set_level(1.0);
    run(&mut speaking, 60);
    let open = speaking.pose[MOUTH_BOT] + speaking.pose[MOUTH_TOP];
    assert!(open > closed + 4.0, "mouth {closed} -> {open}");

    let mut listening = anim(AiMascotCharacter::Blob, AiMascotState::Listening);
    run(&mut listening, 60);
    let swell = listening.pose[SWELL];
    listening.set_level(1.0);
    run(&mut listening, 60);
    assert!(listening.pose[SWELL] > swell);
}

#[test]
fn reduced_motion_is_a_still_pose_without_a_loop() {
    // `settle` jumps straight to the target and the scene is drawn once; the component test
    // proves the 0 frame requests with `assert_idle`.
    for state in STATES {
        let mut mascot = anim(AiMascotCharacter::Jelly, state);
        mascot.set_level(0.6);
        mascot.settle();
        assert_eq!(mascot.speed, [0.0; key::COUNT]);
        let scene = mascot.scene(true);
        assert!(scene_is_finite(&scene));
    }
}
