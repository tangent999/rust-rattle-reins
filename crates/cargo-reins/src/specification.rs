//! Human-reviewed expectations. Static links are never a verifier result.
use crate::{Options, ReinsConfig, WorkspaceInfo, acceptance::Fields};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub(crate) const FILE: &str = "reins-acceptance.toml";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Spec {
    pub case: Vec<Case>,
    pub requirement: Vec<Requirement>,
    pub counterexample: Vec<Counterexample>,
    pub hotspot: Vec<Hotspot>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Case {
    pub id: String,
    pub requirement: String,
    pub bin: String,
    pub args: Vec<String>,
    pub stdout: String,
    #[serde(default)]
    pub exit: i32,
    pub stderr: Option<String>,
    pub file_before: Option<String>,
    pub file_after: Option<String>,
    pub timeout_seconds: Option<u64>,
    pub max_ms: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hotspot {
    pub bin: String,
    pub symbol: String,
    #[serde(default)]
    pub forbid: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Counterexample {
    id: String,
    case: String,
    stdout: Option<String>,
    stderr: Option<String>,
    file_after: Option<String>,
    exit: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Requirement {
    id: String,
    title: String,
    inputs: String,
    errors: String,
    tolerance: String,
    resources: String,
    performance: String,
    #[serde(default)]
    cases: Vec<String>,
    proof: Option<String>,
    proof_scope: Option<String>,
    oracle: Option<String>,
    zh: Option<Translation>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Translation {
    title: String,
    inputs: String,
    errors: String,
    tolerance: String,
    resources: String,
    performance: String,
    proof_scope: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Contract {
    id: String,
    clauses: String,
    digest: String,
    hints: Vec<&'static str>,
}

impl Contract {
    pub(crate) fn new(id: String, clauses: &str, domain: &str) -> Self {
        let text = clauses.split_whitespace().collect::<String>();
        let mut hints = Vec::new();
        if !text.contains("ensures") && !text.contains("returns") {
            hints.push("no_postcondition");
        }
        if text.contains("ensures(|") && text.contains("|true)")
            || text.contains("ensurestrue")
            || text.contains("requires(false)")
        {
            hints.push("vacuous_clause");
        }
        if text.contains("Result<")
            && !text.contains("spec_result_view(")
            && (!text.contains("Err(") || text.contains("=>true"))
        {
            hints.push("review_error_branch");
        }
        Self {
            id,
            clauses: clauses.to_owned(),
            digest: format!("{:x}", Sha256::digest(format!("{clauses}\n{domain}"))),
            hints,
        }
    }
}

fn contracts(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<Vec<Contract>, String> {
    let mut all = crate::verify_l2::contracts(ws, cfg)?;
    all.extend(crate::verify_l3::contracts(ws, cfg)?);
    all.sort_by(|a, b| a.id.cmp(&b.id).then(a.digest.cmp(&b.digest)));
    Ok(all)
}

fn fingerprints(all: &[Contract]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::<String, String>::new();
    for c in all {
        map.entry(c.id.clone()).or_default().push_str(&c.digest);
    }
    map
}

fn changes(ws: &WorkspaceInfo, all: &[Contract]) -> Result<Option<Vec<String>>, String> {
    let path = ws.root.join("reins.lock");
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let doc = fs::read_to_string(path)
        .map_err(|e| e.to_string())?
        .parse::<toml::Table>()
        .map_err(|e| e.to_string())?;
    let Some(locked) = doc.get("contract_inputs") else {
        return Ok(None);
    };
    let old = locked
        .as_table()
        .ok_or("Invalid contract_inputs in reins.lock")?;
    let new = fingerprints(all);
    let mut diff = Vec::new();
    for (id, value) in old {
        if Some(value.as_str().ok_or("Invalid contract fingerprint")?)
            != new.get(id).map(String::as_str)
        {
            diff.push(id.clone());
        }
    }
    for id in new.keys().filter(|id| !old.contains_key(*id)) {
        diff.push(id.clone());
    }
    Ok(Some(diff))
}

pub(crate) fn lock_section(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<String, String> {
    let all = contracts(ws, cfg)?;
    if let Some(spec) = load(&ws.root.join(FILE))? {
        spec.validate(&all)?;
        challenge_check(&spec.challenges()?)?;
    }
    let section = toml::to_string(&fingerprints(&all)).map_err(|e| e.to_string())?;
    Ok(format!("\n[contract_inputs]\n{section}"))
}

pub(crate) fn check(ws: &WorkspaceInfo, cfg: &ReinsConfig) -> Result<(), String> {
    let all = contracts(ws, cfg)?;
    let changed = changes(ws, &all)?;
    if let Some(diff) = &changed
        && !diff.is_empty()
    {
        return Err(format!(
            "Review changed preconditions, signatures or proof domains: {}",
            diff.join(", ")
        ));
    }
    if let Some(spec) = load(&ws.root.join(FILE))? {
        spec.validate(&all)?;
        challenge_check(&spec.challenges()?)?;
        if spec.requirement.iter().any(|r| r.proof.is_some()) && changed.is_none() {
            return Err("Proof links require a reviewed contract_inputs baseline".into());
        }
        for r in &spec.requirement {
            if r.cases.is_empty() && r.proof.is_none() {
                return Err(format!("incomplete {}: no linked evidence", r.id));
            }
        }
    }
    Ok(())
}

pub(crate) fn load(path: &Path) -> Result<Option<Spec>, String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let spec: Spec = toml::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(spec))
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if id.trim().is_empty() || !seen.insert(id) {
            return Err(format!("Empty or duplicate ID: {id}"));
        }
    }
    Ok(())
}

impl Spec {
    fn validate(&self, all: &[Contract]) -> Result<(), String> {
        if self.case.is_empty() && self.requirement.is_empty() {
            return Err("Expected [[case]] or [[requirement]]".into());
        }
        unique(self.case.iter().map(|c| c.id.as_str()))?;
        unique(self.requirement.iter().map(|r| r.id.as_str()))?;
        unique(self.counterexample.iter().map(|c| c.id.as_str()))?;
        for c in &self.case {
            if c.requirement.trim().is_empty()
                || c.bin.trim().is_empty()
                || (c.file_before.is_some() && c.file_after.is_none())
                || c.timeout_seconds == Some(0)
                || c.max_ms == Some(0)
            {
                return Err(format!(
                    "Invalid case {}: check requirement, binary, file expectation and limits",
                    c.id
                ));
            }
        }
        for r in &self.requirement {
            if [
                &r.title,
                &r.inputs,
                &r.errors,
                &r.tolerance,
                &r.resources,
                &r.performance,
            ]
            .iter()
            .any(|s| s.trim().is_empty())
            {
                return Err(format!("{}: incomplete behavior description", r.id));
            }
            unique(r.cases.iter().map(String::as_str))?;
            for case in &r.cases {
                self.find(case)?;
            }
            if let Some(id) = &r.proof {
                if r.proof_scope.as_ref().is_none_or(|s| s.trim().is_empty())
                    || all.iter().filter(|c| &c.id == id).count() != 1
                {
                    return Err(format!(
                        "{}: specify proof_scope and one unambiguous L2/L3 target: {id}",
                        r.id
                    ));
                }
            } else if r.proof_scope.is_some() {
                return Err(format!("{}: proof_scope requires proof", r.id));
            }
        }
        for counter in &self.counterexample {
            self.find(&counter.case)?;
            if counter.stdout.is_none()
                && counter.stderr.is_none()
                && counter.exit.is_none()
                && counter.file_after.is_none()
            {
                return Err(format!(
                    "{}: expected an independent wrong observation",
                    counter.id
                ));
            }
        }
        Ok(())
    }
    fn find(&self, id: &str) -> Result<&Case, String> {
        self.case
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("Unknown case: {id}"))
    }
    pub(crate) fn challenges(&self) -> Result<Vec<Value>, String> {
        let mut rows = Vec::new();
        for wrong in &self.counterexample {
            let case = self.find(&wrong.case)?;
            // Unspecified observations match the reference. Changing an unchecked
            // channel cannot count as a rejection.
            let rejected = wrong.stdout.as_ref().is_some_and(|s| s != &case.stdout)
                || wrong.exit.is_some_and(|x| x != case.exit)
                || wrong
                    .stderr
                    .as_ref()
                    .zip(case.stderr.as_ref())
                    .is_some_and(|(a, b)| a != b)
                || wrong
                    .file_after
                    .as_ref()
                    .zip(case.file_after.as_ref())
                    .is_some_and(|(a, b)| a != b);
            let ids = self
                .requirement
                .iter()
                .filter(|r| r.cases.contains(&case.id))
                .map(|r| &r.id)
                .collect::<Vec<_>>();
            rows.push(json!({"id":wrong.id,"case":case.id,"requirements":ids,"rejected":rejected}));
        }
        Ok(rows)
    }
}

pub(crate) fn challenge_check(rows: &[Value]) -> Result<(), String> {
    if let Some(row) = rows.iter().find(|v| v.field("rejected") != true) {
        return Err(format!(
            "Counterexample not rejected: {} (case {}, requirements {}). Add or correct the missing output/exit expectation.",
            row.field("id"),
            row.field("case"),
            row.field("requirements")
        ));
    }
    Ok(())
}

pub(crate) fn rows(spec: &Spec, report: &Value) -> Vec<Value> {
    let mut result = Vec::new();
    for r in &spec.requirement {
        let mut evidence = Vec::new();
        let mut gaps = Vec::new();
        for id in &r.cases {
            let case = report
                .field("cases")
                .as_array()
                .and_then(|a| a.iter().find(|v| v.field("id") == id.as_str()));
            if let Some(c) = case {
                evidence.push(json!({"kind":"example","id":id,"work":c.field("work")}));
                if !c.field("max_ms").is_null() {
                    evidence.push(json!({"kind":"measurement","id":id,"elapsed_us":c.field("elapsed_us"),"max_ms":c.field("max_ms")}));
                }
            } else {
                gaps.push(id.clone());
            }
        }
        if let Some(proof) = &r.proof {
            let (gate, kind) = if proof.contains("::exec::") {
                ("verus", "deductive")
            } else {
                ("kani", "bounded")
            };
            let package = proof.split("::").next().unwrap_or_default();
            let marker = format!(
                "OK ({} package {package}: ",
                if gate == "verus" { "Verus" } else { "Kani" }
            );
            let step = report.field("steps").as_array().and_then(|a| {
                a.iter().find(|s| {
                    s.field("name") == gate
                        && s.field("status") == "passed"
                        && s.field("summary").as_array().is_some_and(|items| {
                            items.iter().any(|line| {
                                line.as_str()
                                    .is_some_and(|text| text.trim_start().starts_with(&marker))
                            })
                        })
                })
            });
            if let Some(s) = step {
                evidence.push(json!({"kind":kind,"target":proof,"scope":r.proof_scope,"package_log":s.field("log"),"basis":"reviewed link + package verification","reused_from":s.field("reused_from")}));
            } else {
                gaps.push(proof.clone());
            }
        }
        if r.cases.is_empty() && r.proof.is_none() {
            gaps.push("no_linked_evidence".into());
        }
        result.push(json!({"requirement":r,"evidence":evidence,"gaps":gaps}));
    }
    result
}

fn diff(before: &Spec, after: &Spec) -> Vec<Value> {
    let mut changes = Vec::new();
    let a = json!(before);
    let b = json!(after);
    for group in ["case", "requirement", "counterexample", "hotspot"] {
        let entries = |v: &Value| {
            v.field(group)
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, r)| {
                    (
                        r.field("id")
                            .as_str()
                            .map_or_else(|| i.to_string(), String::from),
                        r,
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        let old = entries(&a);
        let new = entries(&b);
        for id in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
            let prev = old.get(id).unwrap_or(&Value::Null);
            let next = new.get(id).unwrap_or(&Value::Null);
            let fields = [prev, next]
                .into_iter()
                .filter_map(Value::as_object)
                .flat_map(|m| m.keys())
                .collect::<BTreeSet<_>>();
            for field in fields {
                if prev.field(field) != next.field(field) {
                    let impact = match field.as_str() {
                        "tolerance" => "output_equivalence_changed",
                        "inputs" | "proof" | "proof_scope" | "cases" | "args" => {
                            "review_domain_or_evidence_reduction"
                        }
                        _ => "review_behavior_or_limits",
                    };
                    changes.push(json!({"id":id,"group":group,"field":field,"before":prev.field(field),"after":next.field(field),"impact":impact}));
                }
            }
        }
    }
    changes
}

pub(crate) fn display(data: &Value, opts: &Options) {
    if let Some(rows) = data.field("requirements").as_array() {
        for row in rows {
            let r = row.field("requirement");
            let field = |key: &str| {
                r.field("zh")
                    .field(key)
                    .as_str()
                    .filter(|_| opts.zh)
                    .or_else(|| r.field(key).as_str())
                    .unwrap_or("—")
            };
            println!("\n{} · {}", field("id"), field("title"));
            for (key, en, zh) in [
                ("inputs", "Inputs", "输入范围"),
                ("errors", "Errors", "错误行为"),
                ("tolerance", "Tolerance", "输出误差"),
                ("resources", "Resources", "资源"),
                ("performance", "Performance", "性能"),
                ("oracle", "Reference", "参考实现"),
                ("proof_scope", "Proof scope", "证明范围"),
            ] {
                if field(key) != "—" {
                    println!("  {}  {}", opts.tr(en, zh), field(key));
                }
            }
            for ev in row.field("evidence").as_array().into_iter().flatten() {
                let (label, detail) = match ev.field("kind").as_str() {
                    Some("measurement") => (
                        opts.tr("Measured wall time", "实测耗时"),
                        format!("{} µs / {} ms", ev.field("elapsed_us"), ev.field("max_ms")),
                    ),
                    Some("bounded") => (
                        opts.tr("Bounded · package run", "有界证明 · 包级执行"),
                        ev.field("target").to_string(),
                    ),
                    Some("deductive") => (
                        opts.tr("Deductive · package run", "演绎证明 · 包级执行"),
                        ev.field("target").to_string(),
                    ),
                    _ => (
                        opts.tr("Release case", "交付样例"),
                        ev.field("id").to_string(),
                    ),
                };
                println!("  {label}  {detail}");
            }
            if row.field("gaps").as_array().is_some_and(|a| !a.is_empty()) {
                println!(
                    "  {} {}",
                    opts.tr("Missing or not run", "缺失或未运行"),
                    row.field("gaps")
                );
            }
        }
    }
    for c in data
        .field("counterexamples")
        .as_array()
        .into_iter()
        .flatten()
    {
        let status = if c.field("rejected") == true {
            opts.tr("rejected", "已识别")
        } else {
            opts.tr("MISSED", "漏检")
        };
        println!(
            "{} {} · {status} · {}",
            opts.tr("Counterexample", "错误样例"),
            c.field("id"),
            c.field("case")
        );
    }
    for item in data.field("warnings").as_array().into_iter().flatten() {
        for hint in item.field("hints").as_array().into_iter().flatten() {
            let message = match hint.as_str() {
                Some("review_error_branch") => opts.tr(
                    "Review unconstrained or implicit errors",
                    "请复核未约束或未明确写出的错误分支",
                ),
                Some("vacuous_clause") => opts.tr("Possibly vacuous clause", "契约可能无实际约束"),
                _ => opts.tr("Missing postcondition", "缺少后置条件"),
            };
            println!(
                "{} · {} · {message}",
                opts.tr("Static hint", "静态提示"),
                item.field("target")
            );
        }
    }
    for c in data.field("changes").as_array().into_iter().flatten() {
        let impact = match c.field("impact").as_str() {
            Some("output_equivalence_changed") => {
                opts.tr("Output equivalence may change", "可能不再逐字节相同")
            }
            Some("review_domain_or_evidence_reduction") => opts.tr(
                "Check for reduced scope or evidence",
                "检查输入域或证据是否缩减",
            ),
            _ => opts.tr("Review changed behavior or limits", "请审核行为或限制变更"),
        };
        if c.field("field") != "zh" || opts.zh {
            println!(
                "{} · {}  {} → {}  ({impact})",
                c.field("id"),
                c.field("field"),
                c.field("before"),
                c.field("after")
            );
        }
    }
}

/// Keep machine status codes stable. Show translated requirement prose only
/// when requested. Preserve user-supplied input and expected bytes verbatim.
pub(crate) fn print_json(data: &Value, opts: &Options) {
    let mut copy = data.clone();
    if let Some(rows) = copy.get_mut("requirements").and_then(Value::as_array_mut) {
        for row in rows {
            if let Some(r) = row.get_mut("requirement").and_then(Value::as_object_mut)
                && let Some(Value::Object(local)) = r.remove("zh")
                && opts.zh
            {
                r.extend(local.into_iter().filter(|(_, v)| !v.is_null()));
            }
        }
    }
    if !opts.zh
        && let Some(rows) = copy.get_mut("changes").and_then(Value::as_array_mut)
    {
        for row in rows {
            if row.field("field") == "zh"
                && let Some(obj) = row.as_object_mut()
            {
                obj.remove("before");
                obj.remove("after");
            }
        }
    }
    println!("{copy}");
}

pub(crate) fn review(ws: &WorkspaceInfo, opts: &Options) -> Result<(), String> {
    let cfg = ReinsConfig::load(ws)?;
    let all = contracts(ws, &cfg)?;
    let before = load(&ws.root.join(FILE))?.unwrap_or_default();
    let proposal = opts
        .proposal
        .as_ref()
        .map(|p| load(p)?.ok_or("Missing proposal".to_string()))
        .transpose()?;
    let spec = proposal.as_ref().unwrap_or(&before);
    if !spec.case.is_empty()
        || !spec.requirement.is_empty()
        || ws.root.join(FILE).exists()
        || proposal.is_some()
    {
        spec.validate(&all)?;
    }
    let warnings = warnings(&all);
    let challenges = spec.challenges()?;
    let changed = changes(ws, &all)?;
    let data = json!({"preview":true,"requirements":rows(spec,&Value::Null),"cases":spec.case,"contracts":all,"warnings":warnings,"contract_changes":changed,"counterexamples":challenges,"changes":diff(&before,spec)});
    if opts.json {
        print_json(&data, opts);
    } else {
        println!("{}",opts.tr("Preview only. No approvals, tests or proofs. Output tolerance changes may invalidate byte equality. Review smaller input domains before approval.",
            "仅预览，不批准、不运行测试或证明。放宽误差后可能不再逐字节一致，输入域收缩需人工确认。"));
        display(&data, opts);
        for case in &spec.case {
            println!(
                "{} {} → {:?} ({})",
                case.id,
                json!(case.args),
                case.stdout,
                case.exit
            );
        }
        if let Some(list) = changed.filter(|x| !x.is_empty()) {
            println!(
                "{} {:?}",
                opts.tr("Changed proof inputs", "证明前提或输入域已变化"),
                list
            );
        }
        if spec.case.is_empty() && spec.requirement.is_empty() {
            println!(
                "{}",
                opts.tr("No acceptance specification yet.", "尚未设置验收规格。")
            );
        }
    }
    challenge_check(&challenges)
}

pub(crate) fn warnings(all: &[Contract]) -> Vec<Value> {
    all.iter()
        .filter(|c| !c.hints.is_empty())
        .map(|c| json!({"target":c.id,"hints":c.hints,"clauses":c.clauses}))
        .collect()
}

pub(crate) fn prepare(
    ws: &WorkspaceInfo,
    cfg: &ReinsConfig,
    data: &mut Value,
) -> Result<Option<Spec>, String> {
    let all = contracts(ws, cfg)?;
    *data.slot("contract_changes")? = json!(changes(ws, &all)?);
    *data.slot("warnings")? = json!(warnings(&all));
    if let Some(spec) = load(&ws.root.join(FILE))? {
        spec.validate(&all)?;
        *data.slot("requirements")? = json!(rows(&spec, &Value::Null));
        let cases = spec.challenges()?;
        *data.slot("counterexamples")? = json!(cases);
        challenge_check(&cases)?;
        for r in &spec.requirement {
            if r.cases.is_empty() && r.proof.is_none() {
                return Err(format!("incomplete {}: no linked evidence", r.id));
            }
        }
        return Ok(Some(spec));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[[case]]
id="c"
requirement="print negative integer"
bin="demo"
args=["-7"]
stdout="-7"
max_ms=500
[[requirement]]
id="s"
title="decimals"
inputs="integer"
tolerance="exact"
errors="reject invalid input"
resources="one line"
performance="500 ms"
cases=["c"]
"#;

    #[test]
    fn wrong_observations_must_be_checked() {
        for (field, caught) in [
            ("stdout=\"7\"", true),
            ("stdout=\"-07\"", true),
            ("exit=1", true),
            ("stdout=\"-7\"", false),
            ("stderr=\"extra\"", false),
            ("file_after=\"bad\"", false),
        ] {
            let spec: Spec = toml::from_str(&format!(
                "{SAMPLE}\n[[counterexample]]\nid=\"wrong\"\ncase=\"c\"\n{field}"
            ))
            .expect("valid document");
            spec.validate(&[]).expect("linked case");
            let challenges = spec.challenges().expect("observations");
            assert_eq!(challenge_check(&challenges).is_ok(), caught);
        }
    }

    #[test]
    fn spec_links_reject_ambiguous_and_unknown_evidence() {
        let bad: Spec =
            toml::from_str(&SAMPLE.replace("cases=[\"c\"]", "cases=[\"no\"]")).expect("format");
        assert!(bad.validate(&[]).is_err());
        let dup: Spec = toml::from_str(&SAMPLE.repeat(2)).expect("format");
        assert!(dup.validate(&[]).is_err());
        assert!(toml::from_str::<Spec>(&format!("{SAMPLE}\nperformance_typo=1")).is_err());
        let proof: Spec = toml::from_str(&format!(
            "{SAMPLE}\nproof=\"x::exec::f\"\nproof_scope=\"all\""
        ))
        .expect("format");
        assert!(proof.validate(&[]).is_err());
        let link = || Contract::new("x::exec::f".into(), "ensures out == input", "");
        assert!(proof.validate(&[link(), link()]).is_err());
        proof.validate(&[link()]).expect("unique target");
    }

    #[test]
    fn only_actual_matching_proof_steps_count() {
        let spec: Spec = toml::from_str(&format!(
            "{SAMPLE}\nproof=\"demo::exec::f\"\nproof_scope=\"all\""
        ))
        .expect("format");
        let evidence = |pkg: &str, status: &str| json!({"cases":[{"id":"c","max_ms":500,"elapsed_us":71}],"steps":[{"name":"verus","status":status,"summary":[format!("  OK (Verus package {pkg}: 1 verified)")]}]});
        assert_eq!(rows(&spec, &Value::Null)[0]["evidence"], json!([]));
        for (pkg, status) in [("demo", "failed"), ("other", "passed")] {
            assert_eq!(
                rows(&spec, &evidence(pkg, status))[0]["gaps"],
                json!(["demo::exec::f"])
            );
        }
        let complete = rows(&spec, &evidence("demo", "passed"));
        assert_eq!(complete[0]["gaps"], json!([]));
        assert_eq!(complete[0]["evidence"][1]["kind"], "measurement");
        assert_eq!(complete[0]["evidence"][2]["kind"], "deductive");
    }

    #[test]
    fn hints_and_domain_changes_are_not_proofs() {
        let old = Contract::new("A".into(), "Result<u8,E> ensures (|r| true)", "unwind(8)");
        let new = Contract::new("A".into(), &old.clauses, "unwind(2)");
        assert!(old.hints.contains(&"review_error_branch"));
        assert!(old.hints.contains(&"vacuous_clause"));
        assert_ne!(old.digest, new.digest);
        let spec: Spec = toml::from_str(SAMPLE).expect("valid");
        let narrow: Spec =
            toml::from_str(&SAMPLE.replace("inputs=\"integer\"", "inputs=\"positive only\""))
                .expect("valid");
        assert_eq!(
            diff(&spec, &narrow)[0]["impact"],
            "review_domain_or_evidence_reduction"
        );
    }
}
