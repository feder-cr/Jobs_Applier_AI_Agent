import { expect, test } from "bun:test";
import { clean, cleanLine, httpsLink, plainText } from "./text";

test("control characters and turned text are taken out, lines and other languages stay", () => {
  expect(clean(" Clear\u001b[2J screen\u0007\r\nnext\tline ")).toBe("Clear[2J screen\nnext\tline");
  expect(cleanLine("Pay\u202e 000,1\u202c\n a  week")).toBe("Pay 000,1 a week");
  expect(clean("مرحبا 👩‍💻 São Paulo")).toBe("مرحبا 👩‍💻 São Paulo");
});

test("only https links are links", () => {
  expect(httpsLink("https://example.com/terms")).toBe("https://example.com/terms");
  for (const url of ["http://example.com", "javascript:alert(1)", "data:text/html,x", "//example.com", ""]) {
    expect(httpsLink(url)).toBeNull();
  }
});

test("a job's HTML reads as paragraphs and bullets", () => {
  const html = `<html><head><title>x</title><style>p{color:red}</style></head><body><h2>About&nbsp;us</h2>
    <p>We bake   bread &amp; <b>cakes</b>.<br>Every day.</p><!-- <p>old</p> -->
    <ul><li>Flour</li><li><p>Water &#8211; cold</p></li></ul><script>alert("<p>no</p>")</script>
    <p>Read <a href="https://example.com/more">more</a> or <a href="javascript:x">less</a>.</p></body></html>`;
  expect(plainText(html)).toBe(
    "About us\n\nWe bake bread & cakes.\nEvery day.\n\n- Flour\n- Water – cold\n\nRead more (https://example.com/more) or less.",
  );
});

test("plain text stays as it is, with one kind of bullet", () => {
  expect(plainText("What you do\n\n• Bake\n• Sell\n\n\n\nWe pay 5 < 6")).toBe(
    "What you do\n\n- Bake\n- Sell\n\nWe pay 5 < 6",
  );
  expect(plainText("Tasks:\n- One\n- Two\nThen rest")).toBe("Tasks:\n\n- One\n- Two\nThen rest");
});

test("a page made to be slow is not", () => {
  const started = performance.now();
  for (const piece of ["<", "<p", "<!--", "<script>", "&#", "- \n", "<a href=", "\n \n"])
    plainText(piece.repeat(200_000));
  expect(performance.now() - started).toBeLessThan(3000);
});
