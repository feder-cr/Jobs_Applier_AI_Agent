// Words that the checks on a tailored resume treat in their own way.
import { keyOf } from "./words";

const list = (text: string) => text.trim().split(/\s*,\s*/);
const keys = (text: string) =>
  list(text).map((name) =>
    name
      .split(/[\s/-]+/)
      .map(keyOf)
      .join(" "),
  );

/** Tools and methods that are noticed even without their capital: "deployed with kubernetes". Far from all there are. */
export const TOOLS = keys(`
  airflow, airtable, android, ansible, apache, arduino, argocd, asana, asp.net, autocad, aws, azure, bash, bigquery,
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
  zendesk, zapier
`);

/** Names that are also plain words. Only the capital tells them apart, so only the capital counts. */
export const ALSO_WORDS = new Set(
  keys(`
  access, amplitude, angular, assembly, basic, beam, blender, bootstrap, canvas, chef, chrome, clipper, consul, dart,
  dash, eclipse, epic, excel, express, flash, flask, flow, flux, fusion, gatsby, go, gusto, helm, hive,
  illustrator, intercom, jest, keynote, lean, less, linear, looker, loom, make, maple, maya, meteor, miro,
  monday, node, nomad, notion, numbers, oracle, outlook, pages, phoenix, processing, project, puppet, rails, ray,
  react, relay, remix, ruby, rust, salt, segment, sentry, sketch, slack, solid, spark, spring, square, storybook,
  stripe, svelte, swift, tableau, teams, unity, vault, visio, word, zoom
`),
);

/** Ways to begin a line of a resume. A first word with a capital that is none of these has to be in the resume. */
const OPENINGS = new Set(
  list(`
  a, about, across, act, after, all, also, an, analyze, and, answer, any, as, assist, at, audit, back, be, before, began,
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
  via, visit, we, welcome, went, when, where, while, with, within, won, work, write, wrote, i, you
`),
);

export const opens = (key: string): boolean => OPENINGS.has(key) || /^\p{L}{2,}(?:ed|ing|ly)$/u.test(key);

/**
 * Claims a rewrite likes to slip in: who helped with something now leads it. Each needs a word of its own kind in what
 * the person wrote.
 */
export const CLAIMS: RegExp[] = [
  /\b(lead|leads|leading|led|leader|leadership|headed|heading|spearhead\w*|direct(ed|ing|or)|manag(e|es|ed|ing|er|ement)|oversaw|oversee\w*|supervis\w*|chair(ed|ing)?|geleitet|leite(te|n)?|leitung|leiter(in)?|führ(e|te|en|ung)|geführt|verantwort\w*)(?!\p{L})/iu,
  /\b(founded|co-founded|founder|co-founder|invented|inventor|pioneer\w*|gegründet|gründer(in)?)(?!\p{L})/iu,
  /\b(sole|solely|single-handed\w*|alleinig\w*)(?!\p{L})/iu,
  /\b(award\w*|prize\w*|patent\w*|medal\w*|auszeichnung\w*|ausgezeichnet\w*)(?!\p{L})/iu,
  /\b(certified|certification\w*|certificate\w*|licen[sc]ed|accredited|chartered|zertifi\w*)(?!\p{L})/iu,
  /\b(expert\w*|master(y|ed)|guru|world-class|best-in-class|top[ -]perform\w*|experte|expertin)(?!\p{L})/iu,
  /\b(fluent\w*|native|bilingual|multilingual|fließend\w*|muttersprach\w*)(?!\p{L})/iu,
  /\b(ph\.?d|doctorate|mba|bachelor\w*|graduate\w*|degree\w*|diplom\w*)(?!\p{L})/iu,
];
