//! Ranking das memórias (Etapa 3 da especificação). Funções puras, sem banco:
//! os pesos e as constantes ficam todos aqui para serem calibrados com tarefas
//! reais. Prioridade (importância estrutural), confiança (evidências) e
//! relevância (a consulta) são sinais separados e só se juntam no `score`.

/// Pesos da fórmula experimental. Somam 1.
pub const WEIGHTS: Weights = Weights { relevance: 0.35, trust: 0.25, importance: 0.20, utility: 0.10, recency: 0.10 };

/// Meia-vida da recência, em dias: com essa idade a memória vale metade.
pub const RECENCY_HALF_LIFE_DAYS: f64 = 90.0;

/// Confiança assumida quando a memória não tem evidência. Perto de uma
/// declaração fraca, para a memória nova não ficar atrás de uma que só tem
/// evidência declarada, nem na frente de uma verificada.
pub const NEUTRAL_TRUST: f64 = 0.3;

/// Memória com aviso aparece, mas perde posição para uma sem aviso.
pub const NEEDS_VERIFICATION_FACTOR: f64 = 0.85;
pub const DISPUTED_FACTOR: f64 = 0.7;

/// Ponto em que a relevância do bm25 chega a 0,5. O bm25 do FTS5 é negativo
/// (quanto mais negativo, melhor) e sem teto, então se comprime em 0..1.
const BM25_HALF: f64 = 2.0;

#[derive(Debug, Clone, Copy)]
pub struct Weights {
    pub relevance: f64,
    pub trust: f64,
    pub importance: f64,
    pub utility: f64,
    pub recency: f64,
}

/// O que o ranking sabe de uma memória achada.
#[derive(Debug, Clone, Copy)]
pub struct Signals<'a> {
    /// `bm25()` do FTS5 (negativo; mais negativo = mais relevante).
    pub bm25: f64,
    pub confidence: Option<f64>,
    /// 1 a 5.
    pub priority: i64,
    pub successful_use_count: i64,
    pub rejected_count: i64,
    /// Dias desde a última alteração do texto ou verificação, a que for mais recente.
    pub age_days: f64,
    pub status: &'a str,
}

pub fn relevance(bm25: f64) -> f64 {
    let s = (-bm25).max(0.0);
    s / (s + BM25_HALF)
}

pub fn importance(priority: i64) -> f64 {
    priority.clamp(1, 5) as f64 / 5.0
}

/// Fração de usos bem-sucedidos, suavizada: uma memória sem histórico vale
/// 0,5 (não é punida por ser nova) e poucos votos mexem pouco. Quantas vezes
/// foi apenas recuperada não entra, então acesso repetido não infla a nota.
pub fn utility(successful: i64, rejected: i64) -> f64 {
    let (s, r) = (successful.max(0) as f64, rejected.max(0) as f64);
    (s + 1.0) / (s + r + 2.0)
}

pub fn recency(age_days: f64) -> f64 {
    0.5_f64.powf(age_days.max(0.0) / RECENCY_HALF_LIFE_DAYS)
}

pub fn score(s: &Signals) -> f64 {
    let w = WEIGHTS;
    let base = w.relevance * relevance(s.bm25)
        + w.trust * s.confidence.unwrap_or(NEUTRAL_TRUST).clamp(0.0, 1.0)
        + w.importance * importance(s.priority)
        + w.utility * utility(s.successful_use_count, s.rejected_count)
        + w.recency * recency(s.age_days);
    let factor = match s.status {
        "NEEDS_VERIFICATION" => NEEDS_VERIFICATION_FACTOR,
        "DISPUTED" => DISPUTED_FACTOR,
        _ => 1.0,
    };
    base * factor
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Signals<'static> {
        Signals { bm25: -3.0, confidence: Some(0.5), priority: 3, successful_use_count: 0, rejected_count: 0, age_days: 10.0, status: "ACTIVE" }
    }

    #[test]
    fn weights_sum_to_one() {
        let w = WEIGHTS;
        assert!((w.relevance + w.trust + w.importance + w.utility + w.recency - 1.0).abs() < 1e-9);
    }

    #[test]
    fn each_signal_moves_the_score_the_right_way() {
        let b = score(&base());
        assert!(score(&Signals { bm25: -8.0, ..base() }) > b, "mais relevante");
        assert!(score(&Signals { confidence: Some(0.9), ..base() }) > b, "mais confiável");
        assert!(score(&Signals { priority: 5, ..base() }) > b, "mais importante");
        assert!(score(&Signals { successful_use_count: 5, ..base() }) > b, "útil");
        assert!(score(&Signals { rejected_count: 5, ..base() }) < b, "rejeitada");
        assert!(score(&Signals { age_days: 400.0, ..base() }) < b, "velha");
    }

    #[test]
    fn warnings_cost_position_and_invalidated_never_reaches_here() {
        let b = score(&base());
        assert!(score(&Signals { status: "NEEDS_VERIFICATION", ..base() }) < b);
        assert!(score(&Signals { status: "DISPUTED", ..base() }) < score(&Signals { status: "NEEDS_VERIFICATION", ..base() }));
    }

    #[test]
    fn new_memory_is_not_punished_and_repeated_use_has_a_ceiling() {
        assert_eq!(utility(0, 0), 0.5);
        assert!(utility(1000, 0) < 1.0);
        assert!(utility(1000, 0) - utility(100, 0) < 0.01, "cada voto a mais vale menos");
        // Sem evidência pesa como declaração fraca, não como zero.
        assert!(score(&Signals { confidence: None, ..base() }) > score(&Signals { confidence: Some(0.0), ..base() }));
    }

    #[test]
    fn importance_and_trust_stay_separate() {
        // Prioridade alta com confiança baixa não vira "confiável".
        let alta_prioridade = Signals { priority: 5, confidence: Some(0.1), ..base() };
        let alta_confianca = Signals { priority: 1, confidence: Some(0.95), ..base() };
        assert!(score(&alta_prioridade) != score(&alta_confianca));
        assert_eq!(importance(9), 1.0);
        assert!(recency(0.0) == 1.0 && (recency(RECENCY_HALF_LIFE_DAYS) - 0.5).abs() < 1e-9);
    }
}
