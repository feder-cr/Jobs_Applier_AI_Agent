//! Words that the checks on a tailored resume treat in their own way.

use crate::letters::is_letter;
use crate::pattern::pattern;
use crate::words::key_of;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

/// The names in a list, each as the keys of its words: "six sigma", "nodejs".
fn keys(list: &str) -> impl Iterator<Item = String> {
    list.split(',').map(|name| {
        let words = name.split([' ', '\n', '/', '-']).filter(|word| !word.is_empty());
        words.map(key_of).collect::<Vec<_>>().join(" ")
    })
}

/// Tools and methods that are noticed even without their capital: "deployed with kubernetes". Far from all there are.
pub(crate) static TOOLS: LazyLock<Vec<String>> = LazyLock::new(|| {
    keys(
        "airflow, airtable, android, ansible, apache, arduino, argocd, asana, asp.net, autocad, aws, azure, bash, bigquery,
        bitbucket, bloomberg, cassandra, catia, cerner, circleci, clickhouse, cloudflare, cobol, confluence, contentful,
        copilot, couchdb, css, cypress, databricks, datadog, dbt, delphi, django, docker, documentum, drupal, dynamodb,
        elasticsearch, elixir, epicor, erlang, eslint, fastapi, figma, firebase, fortran, gcp, gitlab, github, golang,
        google ads, google analytics, google cloud, grafana, graphql, hadoop, haskell, heroku, hootsuite, html, hubspot,
        indesign, ios, istio, java, javascript, jenkins, jira, jquery, jupyter, kafka, kanban, keras, kibana,
        kotlin, kubernetes, laravel, linux, langchain, machine learning, mailchimp, marketo, matlab, meditech, microsoft
        office, microsoft teams, mixpanel, mongodb, mysql, netsuite, next.js, nginx, node.js, nosql, numpy, okta, openai,
        openshift, opentelemetry, pagerduty, pandas, photoshop, php, postgres, postgresql, power bi, powerpoint,
        powershell, premiere pro, prometheus, pytorch, python, quickbooks, rabbitmq, redis, redshift, redux, revit,
        sagemaker, salesforce, sap, sas, scala, scikit-learn, scrum, selenium, seo, servicenow, sharepoint, shopify, six
        sigma, snowflake, solidity, solidworks, splunk, spring boot, spss, sql, sqlite, stata, supabase, tailwind,
        tensorflow, terraform, trello, twilio, typescript, unix, vercel, vmware, vue, webpack, wordpress, xero,
        zendesk, zapier",
    )
    .collect()
});

/// Names that are also plain words. Only the capital tells them apart, so only the capital counts.
pub(crate) static ALSO_WORDS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    keys(
        "access, amplitude, angular, assembly, basic, beam, blender, bootstrap, canvas, chef, chrome, clipper, consul, dart,
        dash, eclipse, epic, excel, express, flash, flask, flow, flux, fusion, gatsby, go, gusto, helm, hive,
        illustrator, intercom, jest, keynote, lean, less, linear, looker, loom, make, maple, maya, meteor, miro,
        monday, node, nomad, notion, numbers, oracle, outlook, pages, phoenix, processing, project, puppet, rails, ray,
        react, relay, remix, ruby, rust, salt, segment, sentry, sketch, slack, solid, spark, spring, square, storybook,
        stripe, svelte, swift, tableau, teams, unity, vault, visio, word, zoom",
    )
    .collect()
});

/// Ways to begin a line of a resume. A first word with a capital that is none of these has to be in the resume.
static OPENINGS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "a, about, across, act, after, all, also, an, analyze, and, answer, any, as, assist, at, audit, back, be, before, began,
    between, both, bought, bring, brought, build, built, buy, by, call, care, chose, clean, close, coach, code, collect,
    cook, cover, create, cut, daily, deal, dealt, define, deliver, design, develop, did, document, draw, drew, drive, drove,
    during, each, edit, ensure, every, evaluate, find, first, for, found, from, gave, get, give, got, grew, grow, guide,
    handle, held, help, hire, hold, identify, implement, improve, in, inspect, install, it, keep, kept, launch, learnt,
    listen, made, maintain, make, measure, meet, mentor, met, monitor, more, move, my, new, now, of, on, onboard, operate,
    order, organize, our, over, own, pack, paid, pay, perform, plan, prepare, present, process, produce, provide, put, raise,
    ran, read, rebuild, rebuilt, record, redesign, reduce, repair, reply, report, research, resolve, respond, review,
    rewrite, rewrote, run, schedule, sell, sent, serve, set, ship, shipped, simplify, since, so, sold, solve, speak, spent,
    spoke, start, stood, such, support, take, taught, teach, test, that, the, then, these, they, this, those, through, to,
    together, took, track, train, translate, treat, turn, two, under, understand, understood, until, update, upgrade, use,
    via, visit, we, welcome, went, when, where, while, with, within, won, work, write, wrote, i, you"
        .split(',')
        .map(str::trim)
        .collect()
});

pub(crate) fn opens(key: &str) -> bool {
    let is_verb = |stem: &str| stem.chars().nth(1).is_some() && stem.chars().all(is_letter);
    OPENINGS.contains(key)
        || ["ed", "ing", "ly"]
            .iter()
            .any(|end| key.strip_suffix(end).is_some_and(is_verb))
}

/// Claims a rewrite likes to slip in: who helped with something now leads it. Each needs a word of its own kind in what
/// the person wrote.
pub(crate) static CLAIMS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"lead|leads|leading|led|leader|leadership|headed|heading|spearhead\w*|direct(ed|ing|or)|manag(e|es|ed|ing|er|ement)|oversaw|oversee\w*|supervis\w*|chair(ed|ing)?|geleitet|leite(te|n)?|leitung|leiter(in)?|führ(e|te|en|ung)|geführt|verantwort\w*",
        r"founded|co-founded|founder|co-founder|invented|inventor|pioneer\w*|gegründet|gründer(in)?",
        r"sole|solely|single-handed\w*|alleinig\w*",
        r"award\w*|prize\w*|patent\w*|medal\w*|auszeichnung\w*|ausgezeichnet\w*",
        r"certified|certification\w*|certificate\w*|licen[sc]ed|accredited|chartered|zertifi\w*",
        r"expert\w*|master(y|ed)|guru|world-class|best-in-class|top[ -]perform\w*|experte|expertin",
        r"fluent\w*|native|bilingual|multilingual|fließend\w*|muttersprach\w*",
        r"ph\.?d|doctorate|mba|bachelor\w*|graduate\w*|degree\w*|diplom\w*",
    ]
    .iter()
    .map(|words| pattern(&format!(r"(?i)\b(?<claim>{words})(?:\P{{L}}|$)")))
    .collect()
});
