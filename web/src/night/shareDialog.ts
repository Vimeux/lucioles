// Preview of an image, its format, and the share sheet of the phone.

import { errorBox, h } from "../dom";
import { shareImage, type Format, type ShareContent } from "./shareImage";

const FORMATS: [Format, string][] = [
  ["story", "Story"],
  ["square", "Carré"],
];

/** `prepare` runs once the dialog is open: the tap is answered at once. */
export async function openShareDialog(prepare: () => Promise<ShareContent>): Promise<void> {
  const preview = h("img", { alt: "Aperçu de l'image à partager", hidden: true });
  const status = h("p", { class: "detail", role: "status" }, "Je dessine la nuit…");
  const frame = h("div", { class: "share-preview" }, preview, status);
  const switcher = h("div", { class: "segmented small", role: "radiogroup", "aria-label": "Format" });
  const share = h("button", { type: "button", class: "primary", disabled: true }, "Partager");
  const close = h("button", { type: "button" }, "Fermer");
  const error = h("div");
  const dialog = h(
    "dialog",
    { class: "share-dialog", "aria-label": "Image à partager" },
    switcher,
    frame,
    error,
    h("div", { class: "share-actions" }, close, share),
  );

  let content: ShareContent | null = null;
  let format: Format = "story";
  let file: File | null = null;
  let url = "";
  let drawing = 0;

  const fail = (message: string): void => {
    status.hidden = true;
    error.replaceChildren(errorBox(message));
  };
  const draw = async (): Promise<void> => {
    if (!content) return;
    const current = ++drawing;
    share.disabled = true;
    const blob = await shareImage(content, format);
    if (current !== drawing) return; // another format was chosen meanwhile
    file = new File([blob], `${content.name}-${format === "story" ? "story" : "carre"}.png`, { type: "image/png" });
    URL.revokeObjectURL(url);
    url = URL.createObjectURL(blob);
    preview.src = url;
    preview.hidden = false;
    status.hidden = true;
    // Computers without a share sheet save the image instead.
    share.textContent = canShare(file) ? "Partager" : "Enregistrer";
    share.disabled = false;
  };
  const renderFormats = (): void => {
    switcher.replaceChildren(
      ...FORMATS.map(([value, label]) =>
        h(
          "button",
          {
            type: "button",
            role: "radio",
            "aria-checked": value === format ? "true" : "false",
            onclick: () => {
              format = value;
              renderFormats();
              draw().catch(() => fail("Image impossible à créer."));
            },
          },
          label,
        ),
      ),
    );
  };

  share.addEventListener("click", async () => {
    if (!file) return;
    if (!canShare(file)) {
      h("a", { href: url, download: file.name }).click();
      return;
    }
    try {
      await navigator.share({ files: [file] });
    } catch (e) {
      // Closing the share sheet is not a problem.
      if (!(e instanceof DOMException && e.name === "AbortError")) fail("Partage impossible sur cet appareil.");
    }
  });
  const leave = (): void => dialog.close();
  close.addEventListener("click", leave);
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) leave();
  });
  window.addEventListener("hashchange", leave);
  dialog.addEventListener("close", () => {
    window.removeEventListener("hashchange", leave);
    URL.revokeObjectURL(url);
    dialog.remove();
  });

  renderFormats();
  document.body.append(dialog);
  dialog.showModal();
  try {
    content = await prepare();
    await draw();
  } catch {
    fail("Image impossible à créer. Réessaie dans un instant.");
  }
}

function canShare(file: File): boolean {
  return typeof navigator.canShare === "function" && navigator.canShare({ files: [file] });
}
