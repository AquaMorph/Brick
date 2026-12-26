//! Buddy's acts for the website (B21), which draws them itself: the pose of
//! every drawing at [`KEY_RATE`], in `website/assets/js/buddy-acts.json`. A
//! test keeps the file as the program has them, and writes it when
//! `BRICK_WRITE_ACTS` is set (`docs/website.md`).

use std::path::Path;

use brick_icon::buddy::{KEY_RATE, Pose, REST, ROOM, Routine};

const FILE: &str = "../../website/assets/js/buddy-acts.json";

/// A number to three places, which is far finer than a pixel.
fn number(value: f32) -> String {
    // Adding zero makes a negative zero a plain one.
    format!("{}", (value * 1000.0).round() / 1000.0 + 0.0)
}

fn pair([a, b]: [f32; 2]) -> String {
    format!("[{},{}]", number(a), number(b))
}

/// The fields of `pose` that differ from `rest`, or all of them without it,
/// as a JSON object.
fn object(pose: &Pose, rest: Option<&Pose>) -> String {
    let fields = |pose: &Pose| {
        // Taken apart, so a new field is not forgotten here.
        let Pose {
            x,
            y,
            turn,
            pivot,
            box_x,
            box_y,
            box_turn,
            stretch,
            lean,
            depth,
            step,
            feet_up,
            feet_turn,
            handle,
            lid,
            button,
            screen,
            face,
            eyes,
            open,
            wink,
            slant,
            eye_size,
            mouth,
            smile,
            gape,
            mouth_x,
        } = *pose;
        [
            ("x", number(x)),
            ("y", number(y)),
            ("turn", number(turn)),
            ("pivot", pair(pivot)),
            ("box_x", number(box_x)),
            ("box_y", number(box_y)),
            ("box_turn", number(box_turn)),
            ("stretch", number(stretch)),
            ("lean", number(lean)),
            ("depth", pair(depth)),
            ("step", number(step)),
            ("feet_up", pair(feet_up)),
            ("feet_turn", pair(feet_turn)),
            ("handle", pair(handle)),
            ("lid", number(lid)),
            ("button", number(button)),
            ("screen", format!("\"{screen:?}\"")),
            ("face", pair(face)),
            ("eyes", format!("\"{eyes:?}\"")),
            ("open", number(open)),
            ("wink", number(wink)),
            ("slant", number(slant)),
            ("eye_size", number(eye_size)),
            ("mouth", number(mouth)),
            ("smile", number(smile)),
            ("gape", number(gape)),
            ("mouth_x", number(mouth_x)),
        ]
    };
    let rest = rest.map(fields);
    let changed: Vec<String> = fields(pose)
        .into_iter()
        .enumerate()
        .filter(|(n, field)| rest.as_ref().is_none_or(|rest| rest[*n] != *field))
        .map(|(_, (name, value))| format!("\"{name}\":{value}"))
        .collect();
    format!("{{{}}}", changed.join(","))
}

/// Checks that the website has the surprises named in `idle` and `poked`
/// and the drawings of `routines`, or writes them.
pub fn check(
    idle: &[String],
    poked: &[String],
    routines: impl Iterator<Item = (String, &'static Routine)>,
) {
    let acts: Vec<String> = routines
        .map(|(name, routine)| {
            let last = (routine.seconds() * KEY_RATE).round() as usize;
            let drawings: Vec<String> = (0..=last)
                .map(|n| object(&routine.pose(n as f32), Some(&REST)))
                .collect();
            format!(
                "    \"{name}\": {{\"prop\": \"{:?}\", \"drawings\": [\n      {}\n    ]}}",
                routine.prop,
                drawings.join(",\n      ")
            )
        })
        .collect();
    let json = format!(
        "{{\n  \"room\": {ROOM:?},\n  \"rest\": {},\n  \"idle\": {idle:?},\n  \"poked\": {poked:?},\n  \"acts\": {{\n{}\n  }}\n}}\n",
        object(&REST, None),
        acts.join(",\n")
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    if std::env::var_os("BRICK_WRITE_ACTS").is_some() {
        std::fs::write(&path, json).unwrap();
        return;
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        alike(&kept, &json),
        "the website's acts are not the program's: run \
         `BRICK_WRITE_ACTS=1 cargo test -p brick the_website_has_the_same_acts`"
    );
}

/// Whether two files say the same, give or take the last place of a number,
/// which differs between platforms, and how lines end.
fn alike(a: &str, b: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| c.is_whitespace() || "{}[]:,".contains(c))
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (a, b) = (words(a), words(b));
    a.len() == b.len()
        && a.iter().zip(&b).all(|(a, b)| {
            a == b
                || matches!(
                    (a.parse::<f32>(), b.parse::<f32>()),
                    (Ok(a), Ok(b)) if (a - b).abs() < 0.0015
                )
        })
}
