//! Confiabilidade de uma memória, calculada só a partir das evidências dela.
//!
//! É determinística e não depende de nota dada por LLM. Os pesos ficam todos
//! aqui, num lugar só, para serem calibrados com tarefas reais.
//!
//! Regra:
//! - Cada evidência vale `peso do tipo × fator`. O fator é 1,0 quando a afirmação foi
//!   **verificada** (execução `PASS` ligada à evidência, ou revisão humana) e
//!   `UNCHECKED_FACTOR` quando só foi declarada, sem verificação.
//! - Evidências que sustentam se somam como probabilidades independentes
//!   (`1 − Π(1 − wᵢ)`): várias fontes fracas valem mais que uma, mas nunca passam de 1.
//! - Evidências que contradizem (resultado `CONTRADICTS`, inclusive teste que falhou)
//!   formam o mesmo tipo de soma, e a confiança final é `apoio × (1 − contradição)`.
//! - Sem nenhuma evidência a confiança fica vazia (`None`), não zero: ainda não há base.
//! - O commit em que a evidência foi observada é guardado, mas só passa a pesar
//!   na revalidação (Fase 5).

pub struct EvidenceView<'a> {
    pub kind: &'a str,
    /// `SUPPORTS`, `CONTRADICTS` ou `INCONCLUSIVE`.
    pub result: &'a str,
    /// Status da verificação ligada (`PASS`, `FAIL`...), se houver.
    pub verification: Option<&'a str>,
}

/// Peso de cada tipo de evidência: quanto ele prova, quando verificado.
const KIND_WEIGHTS: &[(&str, f64)] = &[
    ("E2E_TEST", 1.0),
    ("INTEGRATION_TEST", 0.9),
    ("UNIT_TEST", 0.8),
    ("API_CONTRACT", 0.8),
    ("SPECIFICATION", 0.7),
    ("HUMAN_REVIEW", 0.7),
    ("SOURCE_CODE", 0.6),
    ("DOCUMENTATION", 0.5),
    ("GIT_COMMIT", 0.4),
    ("AGENT_REPORT", 0.2),
];

/// Fator de uma evidência que só foi declarada, sem verificação.
const UNCHECKED_FACTOR: f64 = 0.3;

fn weight(kind: &str) -> f64 {
    KIND_WEIGHTS.iter().find(|(k, _)| *k == kind).map_or(0.0, |(_, w)| *w)
}

fn is_verified(e: &EvidenceView) -> bool {
    e.verification == Some("PASS") || e.kind == "HUMAN_REVIEW"
}

/// `1 − Π(1 − pᵢ)`
fn noisy_or(values: impl Iterator<Item = f64>) -> f64 {
    1.0 - values.fold(1.0, |acc, p| acc * (1.0 - p.clamp(0.0, 1.0)))
}

pub fn confidence(evidence: &[EvidenceView]) -> Option<f64> {
    if evidence.is_empty() {
        return None;
    }
    let support = noisy_or(evidence.iter().filter(|e| e.result == "SUPPORTS").map(|e| {
        let factor = if is_verified(e) { 1.0 } else { UNCHECKED_FACTOR };
        weight(e.kind) * factor
    }));
    let contradiction = noisy_or(evidence.iter().filter(|e| e.result == "CONTRADICTS").map(|e| weight(e.kind)));
    let value = support * (1.0 - contradiction);
    Some((value * 1000.0).round() / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev<'a>(kind: &'a str, result: &'a str, verification: Option<&'a str>) -> EvidenceView<'a> {
        EvidenceView { kind, result, verification }
    }

    #[test]
    fn no_evidence_means_no_confidence() {
        assert_eq!(confidence(&[]), None);
    }

    #[test]
    fn unchecked_declaration_is_weak_and_verified_test_is_strong() {
        let declared = confidence(&[ev("UNIT_TEST", "SUPPORTS", None)]).unwrap();
        let verified = confidence(&[ev("UNIT_TEST", "SUPPORTS", Some("PASS"))]).unwrap();
        assert_eq!(declared, 0.24); // 0,8 × 0,3
        assert_eq!(verified, 0.8);
        assert!(verified > declared);
    }

    #[test]
    fn several_sources_add_up_but_never_pass_one() {
        let two = confidence(&[ev("SOURCE_CODE", "SUPPORTS", None), ev("SOURCE_CODE", "SUPPORTS", None)]).unwrap();
        let one = confidence(&[ev("SOURCE_CODE", "SUPPORTS", None)]).unwrap();
        assert!(two > one);
        let many: Vec<_> = (0..20).map(|_| ev("E2E_TEST", "SUPPORTS", Some("PASS"))).collect();
        assert!(confidence(&many).unwrap() <= 1.0);
    }

    #[test]
    fn contradicting_evidence_lowers_confidence() {
        let ok = confidence(&[ev("UNIT_TEST", "SUPPORTS", Some("PASS"))]).unwrap();
        let disputed = confidence(&[ev("UNIT_TEST", "SUPPORTS", Some("PASS")), ev("E2E_TEST", "CONTRADICTS", Some("FAIL"))]).unwrap();
        assert_eq!(disputed, 0.0, "contradição de peso 1,0 anula o apoio");
        assert!(disputed < ok);
    }

    #[test]
    fn inconclusive_counts_for_nothing_and_agent_report_is_weak() {
        assert_eq!(confidence(&[ev("UNIT_TEST", "INCONCLUSIVE", Some("PARTIAL"))]), Some(0.0));
        assert!(confidence(&[ev("AGENT_REPORT", "SUPPORTS", None)]).unwrap() < 0.1);
    }

    #[test]
    fn human_review_counts_as_verified() {
        assert_eq!(confidence(&[ev("HUMAN_REVIEW", "SUPPORTS", None)]), Some(0.7));
    }
}
