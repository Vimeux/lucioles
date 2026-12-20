// Photos: grid of thumbnails, upload from the phone, full-screen viewer.

import { api, ApiError, photoUrl, thumbUrl, type Photo } from "../api";
import { errorBox, h } from "../dom";
import { icon } from "../icons";
import { formatDate } from "../format";
import { preparePhoto, type PreparedPhoto } from "../photoPrepare";

interface Upload {
  id: string; // same id on every attempt: the server never stores it twice
  file: File;
  prepared?: PreparedPhoto;
}

const photos = (n: number): string => `${n} photo${n > 1 ? "s" : ""}`;

function grid(list: Photo[], open: (index: number) => void): HTMLElement {
  return h(
    "ul",
    { class: "photo-grid" },
    ...list.map((photo, index) =>
      h(
        "li",
        {},
        h(
          "button",
          {
            type: "button",
            "aria-label": photo.caption ?? `Photo ${index + 1} sur ${list.length}`,
            onclick: () => open(index),
          },
          h("img", { src: thumbUrl(photo.file), alt: "", loading: "lazy", decoding: "async" }),
        ),
      ),
    ),
  );
}

/** Photos of a trip, with the upload button. `count()` is used before deleting the trip. */
export async function tripPhotos(
  tripId: number,
): Promise<{ element: HTMLElement; count: () => number }> {
  let list = await api.tripPhotos(tripId);
  let failed: Upload[] = [];
  let sending = false;

  const gallery = h("div");
  const status = h("p", { class: "photo-status", role: "status", hidden: true });
  const problem = h("div");
  const input = h("input", {
    type: "file",
    accept: "image/*",
    multiple: true,
    hidden: true,
    "aria-label": "Choisir des photos",
  });
  const add = h("button", { type: "button", onclick: () => input.click() }, icon("plus"), "Ajouter des photos");

  const refresh = (): void => {
    gallery.replaceChildren(
      ...(list.length > 0
        ? [grid(list, (index) => viewer(list, index, (next) => { list = next; refresh(); }))]
        : []),
    );
  };

  const send = async (uploads: Upload[]): Promise<void> => {
    if (sending || uploads.length === 0) return;
    sending = true;
    add.disabled = true;
    failed = [];
    problem.replaceChildren();
    status.hidden = false;
    window.addEventListener("beforeunload", warnBeforeLeaving);
    let reason = "";
    const unreadable: string[] = [];
    // One at a time: steady memory on the phone, and what is sent stays sent.
    for (const [index, upload] of uploads.entries()) {
      status.textContent = `Envoi de la photo ${index + 1} sur ${uploads.length}…`;
      try {
        upload.prepared ??= await preparePhoto(upload.file);
      } catch {
        unreadable.push(upload.file.name); // trying again would not help
        continue;
      }
      try {
        const photo = await api.addPhoto(tripId, { uploadId: upload.id, ...upload.prepared });
        list = [...list.filter((p) => p.id !== photo.id), photo];
        refresh();
      } catch (e) {
        failed.push(upload);
        reason = e instanceof ApiError ? e.message : "Envoi impossible.";
      }
    }
    // Server order: by date taken.
    list = await api.tripPhotos(tripId).catch(() => list);
    refresh();
    window.removeEventListener("beforeunload", warnBeforeLeaving);
    status.hidden = true;
    add.disabled = false;
    sending = false;
    if (unreadable.length > 0) {
      problem.append(errorBox(`Pas une photo lisible : ${unreadable.join(", ")}.`));
    }
    if (failed.length > 0) {
      const again = failed;
      problem.append(
        errorBox(`${photos(again.length)} non envoyée${again.length > 1 ? "s" : ""}. ${reason}`),
        h("button", { type: "button", onclick: () => void send(again) }, "Réessayer"),
      );
    }
  };

  input.addEventListener("change", () => {
    const uploads = [...(input.files ?? [])].map((file) => ({ id: crypto.randomUUID(), file }));
    input.value = ""; // the same photo can be picked again
    void send([...failed, ...uploads]);
  });

  refresh();
  return {
    element: h("section", { class: "photos", "aria-label": "Photos" }, gallery, status, problem, input, add),
    count: () => list.length,
  };
}

/** Photos of every trip of a journey (nothing when there are none). */
export async function journeyPhotos(journeyId: number): Promise<HTMLElement> {
  let list = await api.journeyPhotos(journeyId);
  const section = h("section", { class: "photos journey-photos" });
  const refresh = (): void => {
    section.hidden = list.length === 0;
    section.replaceChildren(
      h("h2", {}, photos(list.length)),
      grid(list, (index) => viewer(list, index, (next) => { list = next; refresh(); })),
    );
  };
  refresh();
  return section;
}

function warnBeforeLeaving(event: BeforeUnloadEvent): void {
  event.preventDefault();
}

/** Full screen: swipe between photos, edit the caption, delete. */
function viewer(initial: Photo[], start: number, onChange: (list: Photo[]) => void): void {
  let list = initial;
  const counter = h("span", { class: "counter", "aria-live": "polite" });
  const message = h("p", { class: "viewer-message", role: "alert", hidden: true });
  const strip = h("div", { class: "strip", tabindex: 0, "aria-label": "Photos" });
  const close = h("button", { type: "button", "aria-label": "Fermer", onclick: () => dialog.close() }, icon("close"));
  const remove = h("button", { type: "button", class: "danger", onclick: () => void deleteCurrent() }, "Supprimer");
  const dialog = h(
    "dialog",
    { class: "viewer", "aria-label": "Photos en plein écran" },
    h("div", { class: "viewer-bar" }, close, counter, remove),
    message,
    strip,
  );

  const current = (): number =>
    Math.min(list.length - 1, Math.max(0, Math.round(strip.scrollLeft / Math.max(1, strip.clientWidth))));
  const updateCounter = (): void => {
    counter.textContent = `${current() + 1} / ${list.length}`;
  };
  const goTo = (index: number, smooth = false): void => {
    strip.scrollTo({ left: index * strip.clientWidth, behavior: smooth ? "smooth" : "instant" });
    updateCounter();
  };
  const fail = (e: unknown, fallback: string): void => {
    message.textContent = e instanceof ApiError ? e.message : fallback;
    message.hidden = false;
  };

  const slide = (photo: Photo): HTMLElement => {
    const caption = h("input", {
      type: "text",
      placeholder: "Ajouter une légende",
      "aria-label": "Légende",
      maxlength: 300,
      enterkeyhint: "done",
      value: photo.caption ?? "",
    });
    caption.addEventListener("change", async () => {
      message.hidden = true;
      try {
        const saved = await api.updatePhoto(photo.id, { caption: caption.value || null });
        list = list.map((p) => (p.id === saved.id ? saved : p));
        onChange(list);
      } catch (e) {
        fail(e, "Légende non enregistrée.");
      }
    });
    caption.addEventListener("keydown", (event) => {
      if (event.key === "Enter") caption.blur();
    });
    const taken = photo.taken_at?.split("T");
    return h(
      "figure",
      {},
      h("img", {
        src: photoUrl(photo.file),
        alt: photo.caption ?? "",
        width: photo.width,
        height: photo.height,
        loading: "lazy",
        decoding: "async",
      }),
      h(
        "figcaption",
        {},
        taken && h("span", { class: "meta" }, `${formatDate(taken[0])} à ${taken[1]}`),
        caption,
      ),
    );
  };

  async function deleteCurrent(): Promise<void> {
    const index = current();
    const photo = list[index];
    if (!confirm("Supprimer cette photo de Lucioles ?")) return;
    message.hidden = true;
    remove.disabled = true;
    try {
      await api.deletePhoto(photo.id);
      list = list.filter((p) => p.id !== photo.id);
      onChange(list);
      if (list.length === 0) return dialog.close();
      strip.children[index].remove();
      goTo(Math.min(index, list.length - 1));
    } catch (e) {
      fail(e, "Suppression impossible.");
    } finally {
      remove.disabled = false;
    }
  }

  strip.append(...list.map(slide));
  strip.addEventListener("scroll", updateCounter, { passive: true });
  dialog.addEventListener("keydown", (event) => {
    if (event.target instanceof HTMLInputElement) return;
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
    event.preventDefault();
    goTo(current() + (event.key === "ArrowRight" ? 1 : -1), true);
  });
  // Rotating the phone keeps the same photo in view.
  let shown = start;
  strip.addEventListener("scrollend", () => (shown = current()));
  const onResize = (): void => goTo(shown);
  const onLeave = (): void => dialog.close();
  window.addEventListener("resize", onResize);
  window.addEventListener("hashchange", onLeave);
  dialog.addEventListener("close", () => {
    window.removeEventListener("resize", onResize);
    window.removeEventListener("hashchange", onLeave);
    dialog.remove();
  });
  document.body.append(dialog);
  dialog.showModal();
  strip.focus({ preventScroll: true });
  goTo(start);
}
