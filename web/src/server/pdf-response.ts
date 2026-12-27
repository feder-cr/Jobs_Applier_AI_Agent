/** A PDF as a file to save. It never opens inside the site, whose keys a script in it could otherwise reach for. */
export function pdfResponse(bytes: Uint8Array, fileName: string): Response {
  const name = encodeURIComponent(fileName).replaceAll("'", "%27");
  return new Response(new Uint8Array(bytes), {
    headers: {
      "Content-Type": "application/pdf",
      "Content-Disposition": `attachment; filename="resume.pdf"; filename*=UTF-8''${name}`,
      "X-Content-Type-Options": "nosniff",
    },
  });
}
