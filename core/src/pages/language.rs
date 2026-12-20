use crate::own::Own;
use crate::{language, root};

pub const ROWS: &[Own] = &[Own {
    name: "language.language",
    here: language::here,
    get: language::current,
    set: |name| {
        language::allows(name)?;
        root::run(language::VERB, &[name])
    },
    choices: Some(language::choices),
}];
