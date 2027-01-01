//! A model in several graphs, each of which takes what it needs of all those
//! before it, by its name.

/// Whether each of `parts`, the names it takes and those it gives, is given all
/// it takes: what is there `first`, and what those before it give. And whether
/// all that is `wanted` comes out. Else one of them is missing.
pub fn fit_together(
    first: &[&str],
    parts: impl IntoIterator<Item = (Vec<String>, Vec<String>)>,
    wanted: &[&str],
) -> bool {
    let mut given: Vec<String> = first.iter().map(|&name| name.to_owned()).collect();
    for (takes, gives) in parts {
        if !takes.iter().all(|name| given.contains(name)) {
            return false;
        }
        given.extend(gives);
    }
    wanted
        .iter()
        .all(|&name| given.iter().any(|each| each == name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_without_one_of_its_parts_is_told() {
        let parts = [
            (&["sound", "length"][..], &["a", "places"][..]),
            (&["a", "places"], &["b"]),
            (&["b", "places", "length"], &["words", "count"]),
        ];
        let fits = |those: &[usize]| {
            let names = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
            let those = those
                .iter()
                .map(|&at| (names(parts[at].0), names(parts[at].1)));
            fit_together(&["sound", "length"], those, &["words", "count"])
        };
        assert!(fits(&[0, 1, 2]));
        for some in [&[0, 1][..], &[0, 2], &[1, 2], &[0], &[]] {
            assert!(!fits(some), "{some:?}");
        }
    }
}
