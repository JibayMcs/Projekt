//! The node registry and the graph errors, built in English: no key is missing and the texts
//! come from the English catalog. No GPU is needed.
//! This file is its own process, and holds a single test: the registry computes its labels once,
//! in the language that is current when it is first built.

use projekt_graph::{GraphError, NodeId, PortType, component, registry};
use projekt_i18n::{LANGUAGES, catalog_of};

#[test]
fn the_registry_and_the_errors_are_complete_in_english() {
    assert!(projekt_i18n::set_language("en"));
    let english = catalog_of(LANGUAGES.iter().position(|l| l.code == "en").unwrap());

    for kind in registry().list() {
        assert_eq!(Some(&kind.label), english.get(&format!("node.{}.label", kind.id)), "{}", kind.id);
        assert!(!kind.category.is_empty(), "{}", kind.id);
        for param in &kind.params {
            assert!(!param.label.is_empty(), "{}.{}", kind.id, param.id);
            assert!(param.choices.iter().all(|c| !c.is_empty()), "{}.{}", kind.id, param.id);
        }
    }
    let _ = component::type_param();

    let id = NodeId(1);
    let errors = [
        GraphError::UnknownNodeKind("x".into()),
        GraphError::UnknownNode(id),
        GraphError::IncompatibleTypes { from: PortType::Texture, to: PortType::Value },
        GraphError::InvalidResolution([0, 9000]),
        GraphError::Cycle,
        GraphError::LegacyFormat(2),
    ];
    for e in errors {
        assert!(!e.to_string().starts_with("error.graph."), "{e:?}");
    }
    assert_eq!(Some(&GraphError::Cycle.to_string()), english.get("error.graph.cycle"));

    // `raw` falls back to French without recording anything: the parity tests of `languages`
    // cover that side. What is recorded here is a key absent from both.
    assert!(projekt_i18n::missing().is_empty(), "missing keys: {:?}", projekt_i18n::missing());
}
