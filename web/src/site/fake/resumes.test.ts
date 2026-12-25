import { expect, test } from "bun:test";
import { readResume } from "@/resume/read";
import { checkTailored } from "@/resume/tailored";
import { FakePerson } from "./person";
import { ADA, inventedProposal } from "./resumes";

test("the invented proposal is one the real checks let through, and more than one kind of change", async () => {
  const own = (await readResume(await new FakePerson("ada@example.com").resumes.upload()))?.document;
  expect(own).toEqual(ADA);
  expect(checkTailored(ADA, inventedProposal(ADA))).toEqual([]);
  const [made] = await new FakePerson("ada@example.com").resumes.tailored();
  expect(made?.changes.length).toBeGreaterThan(5);
});

test("the job says what became of the resume made for it", async () => {
  const ada = new FakePerson("ada@example.com");
  const stateOf = async () => (await ada.job("lst_005")).tailoredResume;
  expect(await stateOf()).toBe("proposed");
  await ada.resumes.approveTailored("lst_005", inventedProposal(ADA));
  expect(await stateOf()).toBe("approved");
  await ada.resumes.deleteTailored("lst_005");
  expect(await stateOf()).toBeNull();
  await ada.deleteData();
  expect(await ada.resumes.tailored()).toEqual([]);
  expect((await ada.resumes.draft()).document.work).toEqual([]);
});
