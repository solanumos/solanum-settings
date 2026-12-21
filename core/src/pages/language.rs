use crate::own::Own;
use crate::{language, region, root};

pub const ROWS: &[Own] = &[
    Own {
        name: "language.language",
        here: language::here,
        get: language::current,
        set: |name| {
            language::allows(name)?;
            root::run(language::VERB, &[name])
        },
        choices: Some(language::choices),
    },
    Own {
        name: "language.formats",
        here: language::here,
        get: region::formats,
        set: region::set_formats,
        choices: Some(region::formats_choices),
    },
];
