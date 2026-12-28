//! What Pi takes for a `models.json` (its `core/model-config.js`): one entry
//! of the wrong shape has it ignore the whole file, so a change is checked
//! whole before it is written, and a file that is ignored already is told by
//! its line.
//!
//! A field Pi has no rule for is allowed. `compat` is only an object here: Pi
//! holds it against one shape for each API and takes it when any fits.

use super::document::{Document, Fault, Kind, Node};

type Check = fn(&Node) -> bool;

fn text(node: &Node) -> bool {
    node.text().is_some_and(|text| !text.is_empty())
}

fn any_text(node: &Node) -> bool {
    node.text().is_some()
}

fn flag(node: &Node) -> bool {
    node.bool().is_some()
}

fn above_zero(node: &Node) -> bool {
    node.number().is_some_and(|number| number > 0.0)
}

fn object(node: &Node) -> bool {
    matches!(node.kind, Kind::Object(_))
}

fn texts(node: &Node) -> bool {
    matches!(node.kind, Kind::List(_)) && node.items().iter().all(any_text)
}

fn map_of_texts(node: &Node) -> bool {
    object(node) && node.members().iter().all(|member| any_text(&member.value))
}

fn levels(node: &Node) -> bool {
    object(node)
        && node.members().iter().all(|member| {
            !super::super::models::LEVELS.contains(&member.key.as_str())
                || matches!(member.value.kind, Kind::Null | Kind::Text(_))
        })
}

fn cost(node: &Node) -> bool {
    ["input", "output", "cacheRead", "cacheWrite"]
        .iter()
        .all(|rate| node.get(rate).is_some_and(|rate| rate.number().is_some()))
}

const TEXT: (Check, &str) = (text, "must be a text that is not empty");
const FLAG: (Check, &str) = (flag, "must be true or false");
const ABOVE_ZERO: (Check, &str) = (above_zero, "must be a number above 0");
const OBJECT: (Check, &str) = (object, "must be an object");
const TEXTS: (Check, &str) = (texts, "must be a list of texts");
const HEADERS: (Check, &str) = (map_of_texts, "must be an object of texts");
const LEVELS: (Check, &str) = (levels, "must give each level a text or null");
const COST: (Check, &str) = (
    cost,
    "must give input, output, cacheRead and cacheWrite as numbers",
);

type Field = (&'static str, (Check, &'static str));

const PROVIDER: &[Field] = &[
    ("name", TEXT),
    ("baseUrl", TEXT),
    ("apiKey", TEXT),
    ("api", TEXT),
    ("headers", HEADERS),
    ("compat", OBJECT),
    ("authHeader", FLAG),
];

/// Of a model, whatever its kind.
const MODEL: &[Field] = &[
    ("name", TEXT),
    ("api", TEXT),
    ("baseUrl", TEXT),
    ("input", TEXTS),
    ("inputLimits", OBJECT),
    ("headers", HEADERS),
    ("compat", OBJECT),
];

/// Of a chat model, and of a change to one.
const CHAT: &[Field] = &[
    ("reasoning", FLAG),
    ("thinkingLevelMap", LEVELS),
    ("promptCache", OBJECT),
    ("contextWindow", ABOVE_ZERO),
    ("maxTokens", ABOVE_ZERO),
    ("samplingParams", OBJECT),
    ("samplingParamsByThinkingLevel", OBJECT),
];

/// Why Pi ignores the file, or nothing where it takes it.
pub fn fault_of(file: &Document) -> Option<Fault> {
    check(file.root()).err().map(|(node, message)| Fault {
        line: file.line_of(node),
        message,
    })
}

type Checked<'a> = Result<(), (&'a Node, String)>;

fn fields<'a>(node: &'a Node, path: &str, rules: &[Field]) -> Checked<'a> {
    for (name, (takes, must)) in rules {
        if let Some(value) = node.get(name)
            && !takes(value)
        {
            return Err((value, format!("{path}{name} {must}.")));
        }
    }
    Ok(())
}

fn check(root: &Node) -> Checked<'_> {
    if !object(root) {
        return Err((root, "It must be an object.".to_owned()));
    }
    if let Some(schema) = root.get("$schema")
        && !any_text(schema)
    {
        return Err((schema, "$schema must be a text.".to_owned()));
    }
    let Some(providers) = root.get("providers") else {
        return Err((root, "It has no providers.".to_owned()));
    };
    if !object(providers) {
        return Err((providers, "providers must be an object.".to_owned()));
    }
    providers
        .members()
        .iter()
        .try_for_each(|member| provider(&member.key, &member.value))
}

fn provider<'a>(id: &str, node: &'a Node) -> Checked<'a> {
    if !object(node) {
        return Err((node, format!("{id} must be an object.")));
    }
    let path = format!("{id}.");
    fields(node, &path, PROVIDER)?;
    if let Some(oauth) = node.get("oauth")
        && oauth.text() != Some("radius")
    {
        return Err((oauth, format!("{path}oauth must be radius.")));
    }
    if let Some(models) = node.get("models") {
        if !matches!(models.kind, Kind::List(_)) {
            return Err((models, format!("{path}models must be a list.")));
        }
        models
            .items()
            .iter()
            .enumerate()
            .try_for_each(|(at, entry)| model(&format!("{path}models {}: ", at + 1), entry))?;
    }
    for changes in [
        "modelOverrides",
        "imageModelOverrides",
        "classifierModelOverrides",
    ] {
        let Some(node) = node.get(changes) else {
            continue;
        };
        if !object(node) {
            return Err((node, format!("{path}{changes} must be an object.")));
        }
        for member in node.members() {
            let path = format!("{path}{changes} {}: ", member.key);
            if !object(&member.value) {
                return Err((&member.value, format!("{path}it must be an object.")));
            }
            fields(&member.value, &path, MODEL)?;
            fields(&member.value, &path, CHAT)?;
        }
    }
    Ok(())
}

fn model<'a>(path: &str, node: &'a Node) -> Checked<'a> {
    if !object(node) {
        return Err((node, format!("{path}it must be an object.")));
    }
    let Some(id) = node.get("id") else {
        return Err((node, format!("{path}it has no id.")));
    };
    if !text(id) {
        return Err((id, format!("{path}id must be a text that is not empty.")));
    }
    fields(node, path, MODEL)?;
    if let Some(cost) = node.get("cost")
        && !(COST.0)(cost)
    {
        return Err((cost, format!("{path}cost {}.", COST.1)));
    }
    match node.get("type").map(|kind| (kind, kind.text())) {
        None | Some((_, Some("chat"))) => fields(node, path, CHAT),
        Some((_, Some("image"))) => Ok(()),
        Some((_, Some("classifier"))) => match node.get("contextWindow") {
            Some(window) if above_zero(window) => Ok(()),
            window => Err((
                window.unwrap_or(node),
                format!("{path}contextWindow {}.", ABOVE_ZERO.1),
            )),
        },
        Some((kind, _)) => Err((
            kind,
            format!("{path}type must be chat, image or classifier."),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::super::document::Dialect;
    use super::*;

    fn fault(text: &str) -> Option<Fault> {
        fault_of(&Document::parse(text, Dialect::Comments).unwrap())
    }

    #[test]
    fn a_file_pi_takes_has_no_fault_whatever_else_is_in_it() {
        assert_eq!(
            fault(
                r#"{
  "$schema": "x",
  "mine": 7,
  "providers": {
    "anthropic": { "baseUrl": "https://proxy.example.com" },
    "lab": {
      "baseUrl": "http://lab:8000/v1", "api": "openai-completions", "apiKey": "$LAB_KEY",
      "headers": { "x-team": "a" }, "compat": { "vllmPriority": 3 }, "note": [1],
      "models": [
        { "id": "a", "reasoning": true, "thinkingLevelMap": { "off": null, "low": "l" },
          "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 } },
        { "type": "image", "id": "b", "api": "x" },
        { "type": "classifier", "id": "c", "api": "x", "contextWindow": 100 }
      ],
      "modelOverrides": { "a": { "contextWindow": 5 } }
    }
  }
}"#
            ),
            None
        );
    }

    #[test]
    fn one_entry_of_the_wrong_shape_is_told_by_its_name_and_line() {
        let entry = |provider: &str| format!("{{\n\"providers\": {{\n\"lab\": {provider}\n}}\n}}");
        for (text, line, says) in [
            ("[]".to_owned(), 1, "an object"),
            ("{\n}".to_owned(), 1, "no providers"),
            ("{\n\"providers\": []\n}".to_owned(), 2, "providers must be"),
            (entry("7"), 3, "lab must be an object"),
            (entry("{ \"apiKey\": \"\" }"), 3, "lab.apiKey must be"),
            (
                entry("{\n\"models\": [{ \"name\": \"x\" }] }"),
                4,
                "models 1: it has no id",
            ),
            (
                entry(
                    "{ \"models\": [{ \"id\": \"a\" },\n{ \"id\": \"b\", \"contextWindow\": \"8k\" }] }",
                ),
                4,
                "lab.models 2: contextWindow must be a number above 0.",
            ),
            (
                entry("{ \"models\": [{ \"id\": \"a\", \"type\": \"video\" }] }"),
                3,
                "type must be",
            ),
            (
                entry("{ \"modelOverrides\": { \"a\": { \"reasoning\": 1 } } }"),
                3,
                "true or false",
            ),
        ] {
            let fault = fault(&text).unwrap();
            assert_eq!(fault.line, line, "{text}: {}", fault.message);
            assert!(fault.message.contains(says), "{}", fault.message);
        }
    }
}
