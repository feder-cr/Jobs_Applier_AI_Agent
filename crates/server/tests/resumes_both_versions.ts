// The version of the site in web/, for resumes_both_versions.rs: it writes some resumes, and says how it reads all.
const given = JSON.parse(await Bun.stdin.text());
const from = (path) => import(`${process.env.WEB}/${path}`);
const { publicApi } = await from("src/server/api.ts");
const { closeDb } = await from("src/server/db.ts");
const { findKey } = await from("src/server/keys.ts");
const { approvedResumeFor, structuredFor, tailoredStateFor } = await from("src/server/resume/index.ts");

for (const { apiKey, draft, better } of given.write) {
  const { resumes } = await publicApi.signedIn(apiKey);
  await resumes.saveDraft(draft);
  await resumes.useDraft();
  await resumes.propose("job_austin", better);
  await resumes.propose("job_berlin", better);
  await resumes.approveTailored("job_austin", better);
}

const base64 = (bytes) => Buffer.from(bytes).toString("base64");
const read = [];
for (const apiKey of given.read) {
  const me = await publicApi.signedIn(apiKey);
  const person = await findKey(apiKey, "person");
  const draft = await me.resumes.draft();
  const { bytes, fileName } = await me.getResume();
  const approved = await approvedResumeFor(person, "job_austin");
  read.push({
    draft,
    upload: await me.resumes.readUpload(),
    tailored: await me.resumes.tailored(),
    profile: await me.profile(),
    fields: await structuredFor(person),
    states: [await tailoredStateFor(person, "job_austin"), await tailoredStateFor(person, "job_berlin")],
    names: [fileName, approved.fileName],
    files: [bytes, approved.bytes].map(base64),
    drawn: [await me.resumes.render(draft), await me.resumes.renderTailored("job_berlin")].map(base64),
  });
}
await closeDb();
console.log(JSON.stringify(read));
process.exit(0);
