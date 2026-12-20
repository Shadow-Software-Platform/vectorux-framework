//! Domain-Agnostic Constraint Forms, ValidityState & Multi-Step Wizard FSM (`REQ-SEM-02`).

use std::collections::{BTreeMap, BTreeSet};

use vux_runtime::builder::{
    Element, checkbox, col, color_picker, combobox, input, number_input, password_input,
    radio_group, row, select, slider, switch, text, textarea, button,
};

use crate::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};

/// Typed field value stored in [`FormModel`].
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Text(String),
    Number(f64),
    Bool(bool),
    OptionIndex(Option<usize>),
    ColorOklch([f64; 4]),
}

impl FieldValue {
    pub fn validate_finite(&self) -> Result<Self, SemError> {
        match self {
            Self::Number(v) => Ok(Self::Number(require_finite_f64(*v, "FieldValue::Number")?)),
            Self::ColorOklch(c) => Ok(Self::ColorOklch([
                require_finite_f64(c[0], "FieldValue::ColorOklch.l")?,
                require_finite_f64(c[1], "FieldValue::ColorOklch.c")?,
                require_finite_f64(c[2], "FieldValue::ColorOklch.h")?,
                require_finite_f64(c[3], "FieldValue::ColorOklch.a")?,
            ])),
            other => Ok(other.clone()),
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(s) => s.trim().is_empty(),
            Self::Number(v) => !v.is_finite(),
            Self::Bool(b) => !*b,
            Self::OptionIndex(opt) => opt.is_none(),
            Self::ColorOklch(_) => false,
        }
    }
}

/// Semantic input kind lowered into pure-vector `vux-runtime` controls.
#[derive(Debug, Clone, PartialEq)]
pub enum SemanticFieldKind {
    Text,
    MaskedSecret,
    MultilineText { rows: u16 },
    Numeric { min: f64, max: f64, step: f64 },
    Toggle,
    Switch,
    SingleChoice { options: Vec<String> },
    DropdownChoice { options: Vec<String> },
    SearchChoice { options: Vec<String> },
    Range { min: f64, max: f64 },
    Color,
}

/// Pure-Rust pattern specification (zero external regex dependencies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternSpec {
    EmailShape,
    DigitsOnly,
    AsciiSlug,
    Glob(String),
    MinComplexity {
        min_upper: usize,
        min_lower: usize,
        min_digit: usize,
    },
}

impl PatternSpec {
    pub fn matches(&self, input_val: &str) -> bool {
        match self {
            Self::EmailShape => {
                if input_val.contains(char::is_whitespace) {
                    return false;
                }
                let Some((local, domain)) = input_val.split_once('@') else {
                    return false;
                };
                if local.is_empty() || domain.is_empty() || domain.contains('@') {
                    return false;
                }
                let Some((host, tld)) = domain.rsplit_once('.') else {
                    return false;
                };
                !host.is_empty() && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
            }
            Self::DigitsOnly => !input_val.is_empty() && input_val.chars().all(|c| c.is_ascii_digit()),
            Self::AsciiSlug => {
                !input_val.is_empty()
                    && input_val
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            }
            Self::Glob(pat) => glob_match(pat, input_val),
            Self::MinComplexity {
                min_upper,
                min_lower,
                min_digit,
            } => {
                let mut upper = 0usize;
                let mut lower = 0usize;
                let mut digit = 0usize;
                for ch in input_val.chars() {
                    if ch.is_ascii_uppercase() {
                        upper += 1;
                    } else if ch.is_ascii_lowercase() {
                        lower += 1;
                    } else if ch.is_ascii_digit() {
                        digit += 1;
                    }
                }
                upper >= *min_upper && lower >= *min_lower && digit >= *min_digit
            }
        }
    }
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            star_t = ti;
            pi += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Declarative constraint validation rule.
#[derive(Debug, Clone, PartialEq)]
pub enum ValidationRule {
    Required,
    MinLen(usize),
    MaxLen(usize),
    Range { min: f64, max: f64 },
    Pattern(PatternSpec),
    Step { base: f64, step: f64 },
    Custom { code: String, message: String },
}

/// Constraint validation output aligned with WHATWG `ValidityState`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ValidityState {
    pub value_missing: bool,
    pub type_mismatch: bool,
    pub pattern_mismatch: bool,
    pub too_short: bool,
    pub too_long: bool,
    pub range_underflow: bool,
    pub range_overflow: bool,
    pub step_mismatch: bool,
    pub custom_error: Option<String>,
    pub messages: Vec<String>,
}

impl ValidityState {
    #[inline]
    pub fn is_valid(&self) -> bool {
        !self.value_missing
            && !self.type_mismatch
            && !self.pattern_mismatch
            && !self.too_short
            && !self.too_long
            && !self.range_underflow
            && !self.range_overflow
            && !self.step_mismatch
            && self.custom_error.is_none()
    }
}

/// Declarative field specification.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldSpec {
    pub id: String,
    pub label: String,
    pub placeholder: String,
    pub kind: SemanticFieldKind,
    pub default_value: FieldValue,
    pub rules: Vec<ValidationRule>,
    pub step_id: Option<String>,
}

impl FieldSpec {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        kind: SemanticFieldKind,
        default_value: FieldValue,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            placeholder: String::new(),
            kind,
            default_value,
            rules: Vec::new(),
            step_id: None,
        }
    }

    pub fn placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }

    pub fn rule(mut self, r: ValidationRule) -> Self {
        self.rules.push(r);
        self
    }

    pub fn step(mut self, step_id: impl Into<String>) -> Self {
        self.step_id = Some(step_id.into());
        self
    }

    pub fn validate_spec(&self) -> Result<(), SemError> {
        if self.id.trim().is_empty() {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidDimension,
                detail: String::from("FieldSpec id must not be empty"),
            });
        }
        self.default_value.validate_finite()?;
        match self.kind {
            SemanticFieldKind::Numeric { min, max, step } => {
                let lo = require_finite_f64(min, "Numeric::min")?;
                let hi = require_finite_f64(max, "Numeric::max")?;
                let st = require_finite_f64(step, "Numeric::step")?;
                if lo >= hi || st <= 0.0 {
                    return Err(SemError::InvalidConstraint {
                        code: SemDiagCode::InvalidScaleBounds,
                        detail: format!("Invalid Numeric bounds [{lo}, {hi}] step={st}"),
                    });
                }
            }
            SemanticFieldKind::Range { min, max } => {
                let lo = require_finite_f64(min, "Range::min")?;
                let hi = require_finite_f64(max, "Range::max")?;
                if lo >= hi {
                    return Err(SemError::InvalidConstraint {
                        code: SemDiagCode::InvalidScaleBounds,
                        detail: format!("Invalid Range bounds [{lo}, {hi}]"),
                    });
                }
            }
            _ => {}
        }
        for rule in &self.rules {
            match rule {
                ValidationRule::Range { min, max } => {
                    let lo = require_finite_f64(*min, "ValidationRule::Range.min")?;
                    let hi = require_finite_f64(*max, "ValidationRule::Range.max")?;
                    if lo > hi {
                        return Err(SemError::InvalidConstraint {
                            code: SemDiagCode::InvalidScaleBounds,
                            detail: format!("ValidationRule::Range min ({lo}) > max ({hi})"),
                        });
                    }
                }
                ValidationRule::Step { base, step } => {
                    require_finite_f64(*base, "ValidationRule::Step.base")?;
                    let st = require_finite_f64(*step, "ValidationRule::Step.step")?;
                    if st <= 0.0 {
                        return Err(SemError::InvalidConstraint {
                            code: SemDiagCode::InvalidScaleBounds,
                            detail: format!("ValidationRule::Step step must be > 0, got {st}"),
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Live state for one field in [`FormModel`].
#[derive(Debug, Clone, PartialEq)]
pub struct FieldRuntimeState {
    pub value: FieldValue,
    pub dirty: bool,
    pub touched: bool,
    pub validity: ValidityState,
}

/// Stateful form container tracking values, dirty/touched flags, and constraint validation.
#[derive(Debug, Clone, PartialEq)]
pub struct FormModel {
    fields: BTreeMap<String, (FieldSpec, FieldRuntimeState)>,
    order: Vec<String>,
    external_custom_errors: BTreeMap<String, String>,
}

impl FormModel {
    pub fn new(specs: Vec<FieldSpec>) -> Result<Self, SemError> {
        let mut fields = BTreeMap::new();
        let mut order = Vec::with_capacity(specs.len());
        for spec in specs {
            spec.validate_spec()?;
            if fields.contains_key(&spec.id) {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::DuplicateFieldId,
                    detail: format!("Duplicate field id '{}'", spec.id),
                });
            }
            let init_val = spec.default_value.validate_finite()?;
            let id = spec.id.clone();
            let validity = evaluate_rules(&spec, &init_val, None);
            fields.insert(
                id.clone(),
                (
                    spec,
                    FieldRuntimeState {
                        value: init_val,
                        dirty: false,
                        touched: false,
                        validity,
                    },
                ),
            );
            order.push(id);
        }
        Ok(Self {
            fields,
            order,
            external_custom_errors: BTreeMap::new(),
        })
    }

    pub fn set_value(&mut self, id: &str, value: FieldValue) -> Result<(), SemError> {
        let clean_val = value.validate_finite()?;
        let ext = self.external_custom_errors.get(id).cloned();
        let Some((spec, state)) = self.fields.get_mut(id) else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownFormField,
                detail: format!("Unknown form field '{id}'"),
            });
        };
        state.value = clean_val;
        state.dirty = true;
        state.validity = evaluate_rules(spec, &state.value, ext);
        Ok(())
    }

    pub fn touch(&mut self, id: &str) -> Result<(), SemError> {
        let Some((_, state)) = self.fields.get_mut(id) else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownFormField,
                detail: format!("Unknown form field '{id}'"),
            });
        };
        state.touched = true;
        Ok(())
    }

    pub fn set_custom_error(&mut self, id: &str, err: Option<String>) -> Result<(), SemError> {
        if !self.fields.contains_key(id) {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownFormField,
                detail: format!("Unknown form field '{id}'"),
            });
        }
        match err {
            Some(msg) => {
                self.external_custom_errors.insert(id.to_string(), msg);
            }
            None => {
                self.external_custom_errors.remove(id);
            }
        }
        let _ = self.validate_field(id)?;
        Ok(())
    }

    pub fn validate_field(&mut self, id: &str) -> Result<&ValidityState, SemError> {
        let ext = self.external_custom_errors.get(id).cloned();
        let Some((spec, state)) = self.fields.get_mut(id) else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownFormField,
                detail: format!("Unknown form field '{id}'"),
            });
        };
        state.validity = evaluate_rules(spec, &state.value, ext);
        Ok(&state.validity)
    }

    pub fn validate_all(&mut self) -> bool {
        let mut all_ok = true;
        for id in &self.order {
            let ext = self.external_custom_errors.get(id).cloned();
            if let Some((spec, state)) = self.fields.get_mut(id) {
                state.touched = true;
                state.validity = evaluate_rules(spec, &state.value, ext);
                if !state.validity.is_valid() {
                    all_ok = false;
                }
            }
        }
        all_ok
    }

    pub fn reset(&mut self) {
        self.external_custom_errors.clear();
        for (spec, state) in self.fields.values_mut() {
            state.value = spec.default_value.clone();
            state.dirty = false;
            state.touched = false;
            state.validity = evaluate_rules(spec, &state.value, None);
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.fields.values().any(|(_, s)| s.dirty)
    }

    pub fn is_valid(&self) -> bool {
        self.fields.values().all(|(_, s)| s.validity.is_valid())
    }

    pub fn get(&self, id: &str) -> Option<&FieldRuntimeState> {
        self.fields.get(id).map(|(_, s)| s)
    }

    pub fn spec(&self, id: &str) -> Option<&FieldSpec> {
        self.fields.get(id).map(|(sp, _)| sp)
    }

    pub fn field_ids(&self) -> &[String] {
        &self.order
    }

    pub fn snapshot_values(&self) -> BTreeMap<String, FieldValue> {
        self.fields
            .iter()
            .map(|(k, (_, st))| (k.clone(), st.value.clone()))
            .collect()
    }

    pub fn restore_values(&mut self, values: &BTreeMap<String, FieldValue>) -> Result<(), SemError> {
        for (id, val) in values {
            let clean = val.validate_finite()?;
            let ext = self.external_custom_errors.get(id).cloned();
            if let Some((spec, state)) = self.fields.get_mut(id) {
                state.value = clean;
                state.validity = evaluate_rules(spec, &state.value, ext);
            }
        }
        Ok(())
    }
}

fn evaluate_rules(
    spec: &FieldSpec,
    value: &FieldValue,
    external_custom: Option<String>,
) -> ValidityState {
    let mut vs = ValidityState::default();
    if let Some(msg) = external_custom {
        vs.messages.push(msg.clone());
        vs.custom_error = Some(msg);
    }

    for rule in &spec.rules {
        match rule {
            ValidationRule::Required => {
                if value.is_empty() {
                    vs.value_missing = true;
                    vs.messages.push(format!("{} is required", spec.label));
                }
            }
            ValidationRule::MinLen(min_len) => {
                if let FieldValue::Text(s) = value {
                    let count = s.chars().count();
                    if count > 0 && count < *min_len {
                        vs.too_short = true;
                        vs.messages.push(format!(
                            "{} must be at least {min_len} characters",
                            spec.label
                        ));
                    }
                }
            }
            ValidationRule::MaxLen(max_len) => {
                if let FieldValue::Text(s) = value
                    && s.chars().count() > *max_len
                {
                    vs.too_long = true;
                    vs.messages.push(format!(
                        "{} must be at most {max_len} characters",
                        spec.label
                    ));
                }
            }
            ValidationRule::Range { min, max } => {
                if let FieldValue::Number(v) = value {
                    if !v.is_finite() {
                        vs.type_mismatch = true;
                        vs.messages.push(format!("{} must be a finite number", spec.label));
                    } else if *v < *min {
                        vs.range_underflow = true;
                        vs.messages
                            .push(format!("{} must be >= {min}", spec.label));
                    } else if *v > *max {
                        vs.range_overflow = true;
                        vs.messages
                            .push(format!("{} must be <= {max}", spec.label));
                    }
                }
            }
            ValidationRule::Pattern(pat) => {
                if let FieldValue::Text(s) = value
                    && !s.is_empty()
                    && !pat.matches(s)
                {
                    if matches!(pat, PatternSpec::EmailShape) {
                        vs.type_mismatch = true;
                    } else {
                        vs.pattern_mismatch = true;
                    }
                    vs.messages
                        .push(format!("{} format is invalid", spec.label));
                }
            }
            ValidationRule::Step { base, step } => {
                if let FieldValue::Number(v) = value
                    && v.is_finite()
                    && step.is_finite()
                    && *step > 0.0
                {
                    let delta = (*v - *base).abs();
                    let rem = delta % *step;
                    let eps = 1e-6 * (*step).max(1.0);
                    if rem > eps && (*step - rem) > eps {
                        vs.step_mismatch = true;
                        vs.messages
                            .push(format!("{} must be a multiple of {step}", spec.label));
                    }
                }
            }
            ValidationRule::Custom { code, message } => {
                let violated = match (code.as_str(), value) {
                    ("non_whitespace", FieldValue::Text(s)) => s.trim().is_empty(),
                    ("no_spaces", FieldValue::Text(s)) => s.chars().any(char::is_whitespace),
                    ("ascii_only", FieldValue::Text(s)) => !s.is_ascii(),
                    ("must_be_true", FieldValue::Bool(b)) => !*b,
                    ("positive", FieldValue::Number(v)) => !v.is_finite() || *v <= 0.0,
                    (c, FieldValue::Text(s)) if let Some(sub) = c.strip_prefix("contains:") => {
                        !s.contains(sub)
                    }
                    (c, FieldValue::Text(s)) if let Some(sub) = c.strip_prefix("not_contains:") => {
                        s.contains(sub)
                    }
                    (c, FieldValue::Text(s)) if let Some(pfx) = c.strip_prefix("prefix:") => {
                        !s.starts_with(pfx)
                    }
                    (c, FieldValue::Text(s)) if let Some(eq) = c.strip_prefix("equals:") => {
                        s != eq
                    }
                    _ => false,
                };
                if violated && vs.custom_error.is_none() {
                    let msg = if message.is_empty() {
                        format!("{} failed custom rule '{code}'", spec.label)
                    } else {
                        message.clone()
                    };
                    vs.custom_error = Some(msg.clone());
                    vs.messages.push(msg);
                }
            }
        }
    }
    vs
}

/// Wizard step completion status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStepStatus {
    Pending,
    Active,
    Completed,
    NeedsReview,
}

/// Single step in a [`WizardFsm`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardStepSpec {
    pub id: String,
    pub title: String,
    pub field_ids: Vec<String>,
    pub dependent_steps: Vec<String>,
}

/// Declarative transition guard between wizard steps.
#[derive(Debug, Clone, PartialEq)]
pub enum TransitionGuard {
    Always,
    CurrentStepValid,
    FieldEquals {
        field_id: String,
        expected: FieldValue,
    },
    FieldNonEmpty {
        field_id: String,
    },
}

/// Directed transition between two wizard steps.
#[derive(Debug, Clone, PartialEq)]
pub struct WizardTransition {
    pub from: String,
    pub to: String,
    pub guard: TransitionGuard,
}

/// Serializable/restorable wizard + form checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct WizardCheckpoint {
    pub current_step: String,
    pub statuses: BTreeMap<String, WizardStepStatus>,
    pub visited: Vec<String>,
    pub values: BTreeMap<String, FieldValue>,
}

/// Deterministic Multi-Step Wizard Finite State Machine (`REQ-SEM-02`).
#[derive(Debug, Clone, PartialEq)]
pub struct WizardFsm {
    steps: BTreeMap<String, WizardStepSpec>,
    step_order: Vec<String>,
    transitions: Vec<WizardTransition>,
    statuses: BTreeMap<String, WizardStepStatus>,
    visited: Vec<String>,
    current_step: String,
}

impl WizardFsm {
    pub fn new(
        steps: Vec<WizardStepSpec>,
        transitions: Vec<WizardTransition>,
        initial_step: &str,
    ) -> Result<Self, SemError> {
        if steps.is_empty() {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidWizardTransition,
                detail: String::from("WizardFsm requires >= 1 step"),
            });
        }
        let mut step_map = BTreeMap::new();
        let mut step_order = Vec::with_capacity(steps.len());
        let mut statuses = BTreeMap::new();
        for st in steps {
            if st.id.trim().is_empty() || step_map.contains_key(&st.id) {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::InvalidWizardTransition,
                    detail: format!("Invalid or duplicate wizard step id '{}'", st.id),
                });
            }
            statuses.insert(st.id.clone(), WizardStepStatus::Pending);
            step_order.push(st.id.clone());
            step_map.insert(st.id.clone(), st);
        }
        if !step_map.contains_key(initial_step) {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Initial wizard step '{initial_step}' does not exist"),
            });
        }
        for tr in &transitions {
            if !step_map.contains_key(&tr.from) || !step_map.contains_key(&tr.to) {
                return Err(SemError::UnknownId {
                    code: SemDiagCode::InvalidWizardTransition,
                    detail: format!("Wizard transition '{} -> {}' references unknown step", tr.from, tr.to),
                });
            }
        }
        statuses.insert(initial_step.to_string(), WizardStepStatus::Active);
        Ok(Self {
            steps: step_map,
            step_order,
            transitions,
            statuses,
            visited: vec![initial_step.to_string()],
            current_step: initial_step.to_string(),
        })
    }

    pub fn current_step(&self) -> &str {
        &self.current_step
    }

    pub fn status(&self, step_id: &str) -> Option<WizardStepStatus> {
        self.statuses.get(step_id).copied()
    }

    pub fn visited(&self) -> &[String] {
        &self.visited
    }

    pub fn step_order(&self) -> &[String] {
        &self.step_order
    }

    pub fn validate_step(&self, step_id: &str, form: &mut FormModel) -> Result<bool, SemError> {
        let Some(spec) = self.steps.get(step_id) else {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Unknown wizard step '{step_id}'"),
            });
        };
        let mut ok = true;
        for fid in &spec.field_ids {
            form.touch(fid)?;
            if !form.validate_field(fid)?.is_valid() {
                ok = false;
            }
        }
        Ok(ok)
    }

    /// Evaluates guarded transitions from the active step and advances deterministically.
    pub fn advance(&mut self, form: &mut FormModel) -> Result<&str, SemError> {
        let step_ok = self.validate_step(&self.current_step, form)?;
        let mut next_target: Option<String> = None;
        for tr in &self.transitions {
            if tr.from != self.current_step {
                continue;
            }
            let guard_ok = match &tr.guard {
                TransitionGuard::Always => true,
                TransitionGuard::CurrentStepValid => step_ok,
                TransitionGuard::FieldEquals { field_id, expected } => {
                    step_ok && form.get(field_id).is_some_and(|s| &s.value == expected)
                }
                TransitionGuard::FieldNonEmpty { field_id } => {
                    step_ok && form.get(field_id).is_some_and(|s| !s.value.is_empty())
                }
            };
            if guard_ok {
                next_target = Some(tr.to.clone());
                break;
            }
        }

        let Some(target) = next_target else {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::FormValidationFailed,
                detail: format!(
                    "No wizard transition guard satisfied from step '{}'",
                    self.current_step
                ),
            });
        };

        self.statuses
            .insert(self.current_step.clone(), WizardStepStatus::Completed);
        self.current_step = target.clone();
        self.statuses.insert(target.clone(), WizardStepStatus::Active);
        if !self.visited.iter().any(|s| s == &target) {
            self.visited.push(target);
        }
        Ok(&self.current_step)
    }

    /// Non-linear jump-back to any previously visited step without losing form data.
    pub fn jump_to(&mut self, target_step: &str) -> Result<(), SemError> {
        if !self.steps.contains_key(target_step) {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Unknown wizard step '{target_step}'"),
            });
        }
        if !self.visited.iter().any(|s| s == target_step) {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidWizardTransition,
                detail: format!("Cannot jump to unvisited wizard step '{target_step}'"),
            });
        }
        if self.current_step != target_step
            && self.statuses.get(&self.current_step) == Some(&WizardStepStatus::Active)
        {
            self.statuses
                .insert(self.current_step.clone(), WizardStepStatus::NeedsReview);
        }
        self.current_step = target_step.to_string();
        self.statuses
            .insert(self.current_step.clone(), WizardStepStatus::Active);
        Ok(())
    }

    /// Invalidates downstream dependent steps (`NeedsReview`) when an upstream step is edited,
    /// strictly preserving all user-entered field values.
    pub fn on_step_edited(&mut self, step_id: &str) {
        let mut queue = vec![step_id.to_string()];
        let mut seen = BTreeSet::new();
        while let Some(cur) = queue.pop() {
            if !seen.insert(cur.clone()) {
                continue;
            }
            if let Some(spec) = self.steps.get(&cur) {
                for dep in &spec.dependent_steps {
                    if self.statuses.get(dep) == Some(&WizardStepStatus::Completed) {
                        self.statuses
                            .insert(dep.clone(), WizardStepStatus::NeedsReview);
                    }
                    queue.push(dep.clone());
                }
            }
        }
    }

    pub fn checkpoint(&self, form: &FormModel) -> WizardCheckpoint {
        WizardCheckpoint {
            current_step: self.current_step.clone(),
            statuses: self.statuses.clone(),
            visited: self.visited.clone(),
            values: form.snapshot_values(),
        }
    }

    pub fn restore(
        &mut self,
        form: &mut FormModel,
        cp: &WizardCheckpoint,
    ) -> Result<(), SemError> {
        if !self.steps.contains_key(&cp.current_step) {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Checkpoint references unknown step '{}'", cp.current_step),
            });
        }
        form.restore_values(&cp.values)?;
        self.current_step = cp.current_step.clone();
        self.statuses = cp.statuses.clone();
        self.visited = cp.visited.clone();
        Ok(())
    }
}

/// Lowers a [`FormModel`] (optionally filtered to `step_filter`) into a pure-vector `vux-runtime` [`Element`].
pub fn lower_form_to_element(
    form: &FormModel,
    step_filter: Option<&str>,
    submit_action_id: &str,
    submit_label: &str,
) -> Element {
    let mut root = col().gap(10.0);

    for id in form.field_ids() {
        let Some(spec) = form.spec(id) else {
            continue;
        };
        if let Some(sf) = step_filter
            && spec.step_id.as_deref() != Some(sf)
        {
            continue;
        }
        let Some(state) = form.get(id) else {
            continue;
        };

        let key = format!("field_{}", spec.id);
        let control = match &spec.kind {
            SemanticFieldKind::Text => {
                let val = match &state.value {
                    FieldValue::Text(s) => s.as_str(),
                    _ => "",
                };
                input(val, &spec.placeholder)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::MaskedSecret => {
                let val = match &state.value {
                    FieldValue::Text(s) => s.as_str(),
                    _ => "",
                };
                password_input(val, &spec.placeholder)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::MultilineText { rows } => {
                let val = match &state.value {
                    FieldValue::Text(s) => s.as_str(),
                    _ => "",
                };
                textarea(val, &spec.placeholder, *rows)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::Numeric { min, max, step } => {
                let val = match state.value {
                    FieldValue::Number(v) => norm_zero_f64(v),
                    _ => *min,
                };
                number_input(&spec.label, val, *min, *max, *step)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::Toggle => {
                let checked = matches!(state.value, FieldValue::Bool(true));
                checkbox(&spec.label, checked)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::Switch => {
                let checked = matches!(state.value, FieldValue::Bool(true));
                switch(&spec.label, checked)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::SingleChoice { options } => {
                let selected = match state.value {
                    FieldValue::OptionIndex(Some(i)) => i,
                    _ => 0,
                };
                radio_group(&spec.label, options.iter().map(String::as_str), selected)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::DropdownChoice { options } => {
                let selected = match state.value {
                    FieldValue::OptionIndex(opt) => opt,
                    _ => None,
                };
                select(
                    &spec.label,
                    options.iter().map(String::as_str),
                    selected,
                    &spec.placeholder,
                )
                .key(key)
                .aria_label(&spec.label)
            }
            SemanticFieldKind::SearchChoice { options } => {
                let query = match &state.value {
                    FieldValue::Text(s) => s.as_str(),
                    _ => "",
                };
                combobox(
                    &spec.label,
                    options.iter().map(String::as_str),
                    query,
                    &spec.placeholder,
                )
                .key(key)
                .aria_label(&spec.label)
            }
            SemanticFieldKind::Range { min, max } => {
                let val = match state.value {
                    FieldValue::Number(v) => norm_zero_f64(v),
                    _ => *min,
                };
                slider(&spec.label, val, *min, *max)
                    .key(key)
                    .aria_label(&spec.label)
            }
            SemanticFieldKind::Color => {
                let [l, c, h_deg, _] = match state.value {
                    FieldValue::ColorOklch(ok) => ok,
                    _ => [0.65, 0.16, 240.0, 1.0],
                };
                color_picker(&spec.label, l, c, h_deg)
                    .key(key)
                    .aria_label(&spec.label)
            }
        };

        let mut field_box = col().gap(4.0);
        // Only widgets that render their own visible caption inside vux-runtime omit the external label.
        if !matches!(
            spec.kind,
            SemanticFieldKind::Toggle
                | SemanticFieldKind::Switch
                | SemanticFieldKind::Range { .. }
                | SemanticFieldKind::Color
        ) {
            field_box = field_box.child(
                text(&spec.label)
                    .key(format!("lbl_{}", spec.id))
                    .font_size(13.0),
            );
        }
        field_box = field_box.child(control);

        if !state.validity.is_valid()
            && (state.touched || state.dirty)
            && let Some(msg) = state.validity.messages.first()
        {
            field_box = field_box.child(
                text(msg)
                    .key(format!("err_{}", spec.id))
                    .font_size(12.0)
                    .text_color([255, 148, 148, 255]),
            );
        }
        root = root.child(field_box);
    }

    if !submit_action_id.is_empty() {
        root = root.child(
            row().child(
                button(submit_label, submit_action_id)
                    .key(format!("btn_{submit_action_id}"))
                    .aria_label(submit_label),
            ),
        );
    }

    root
}
