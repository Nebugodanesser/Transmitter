(() => {
  "use strict";

  const configElement = document.getElementById("config");
  let t = {};
  try {
    t = configElement ? JSON.parse(configElement.textContent || "{}") : {};
  } catch (_) {
    t = {};
  }

  const itemsElement = document.getElementById("items");
  const uploadForm = document.getElementById("upload-form");
  const fileInput = document.getElementById("file-input");
  const dropzone = document.getElementById("dropzone");
  const uploadStatus = document.getElementById("upload-status");
  const uploadProgress = document.getElementById("upload-progress");
  const uploadProgressBar = document.getElementById("upload-progress-bar");
  const textForm = document.getElementById("text-form");
  const textInput = document.getElementById("text-input");
  const textStatus = document.getElementById("text-status");
  const maxBytes = uploadForm ? Number(uploadForm.dataset.maxBytes || 0) : 0;

  const ICON_FILE = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>';
  const ICON_TEXT = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h16"/><path d="M4 11h16"/><path d="M4 16h10"/><path d="M4 21h7"/></svg>';
  const ICON_EMPTY = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/></svg>';

  let lastItemsJson = "";
  let pollTimer = null;

  function setStatus(element, text, kind) {
    if (!element) return;
    element.textContent = text || "";
    element.classList.remove("error", "success");
    if (kind) element.classList.add(kind);
  }

  function makeItem(item) {
    const row = document.createElement("div");
    row.className = "item";
    row.dataset.id = String(item.id);

    const icon = document.createElement("div");
    icon.className = "item-icon";
    icon.innerHTML = item.kind === "text" ? ICON_TEXT : ICON_FILE;

    const body = document.createElement("div");
    body.className = "item-body";

    const name = document.createElement("div");
    name.className = "item-name";
    name.textContent = item.name;
    name.title = item.name;
    body.appendChild(name);

    const meta = document.createElement("div");
    meta.className = "item-meta";
    meta.textContent = (item.kind === "text" ? (t.text || "Text") : (t.file || "File")) + " · " + item.size_label;
    body.appendChild(meta);

    if (item.kind === "text") {
      const pre = document.createElement("pre");
      pre.className = "item-text";
      pre.id = "text-" + item.id;
      pre.textContent = item.text || "";
      body.appendChild(pre);
    }

    const action = document.createElement("div");
    action.className = "item-action";

    if (item.kind === "text") {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "button secondary small";
      button.dataset.copyTarget = "text-" + item.id;
      button.textContent = t.copyText || "Copy text";
      action.appendChild(button);
    } else {
      const link = document.createElement("a");
      link.className = "button secondary small";
      link.href = "download/" + item.id;
      link.setAttribute("download", "");
      link.textContent = t.download || "Download";
      action.appendChild(link);
    }

    row.append(icon, body, action);
    return row;
  }

  function renderItems(items) {
    if (!itemsElement) return;
    itemsElement.replaceChildren();
    if (!items || items.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty";
      const icon = document.createElement("span");
      icon.innerHTML = ICON_EMPTY;
      const label = document.createElement("span");
      label.textContent = t.empty || "Nothing has been shared yet.";
      empty.append(icon, label);
      itemsElement.appendChild(empty);
      return;
    }
    for (const item of items) {
      itemsElement.appendChild(makeItem(item));
    }
  }

  async function refreshItems() {
    try {
      const response = await fetch("api/items", { cache: "no-store" });
      if (!response.ok) return;
      const data = await response.json();
      const serialized = JSON.stringify(data.items || []);
      if (serialized === lastItemsJson) return;
      lastItemsJson = serialized;
      renderItems(data.items || []);
    } catch (_) {
      // The desktop app may have just closed. Keep the last known list.
    }
  }

  function startPolling() {
    if (pollTimer !== null) return;
    pollTimer = window.setInterval(() => {
      if (!document.hidden) refreshItems();
    }, 2500);
  }

  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) refreshItems();
  });

  async function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch (_) {
        // Fall through to the selection-based fallback for plain HTTP.
      }
    }
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.top = "-1000px";
    area.style.left = "-1000px";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.focus();
    area.select();
    area.setSelectionRange(0, area.value.length);
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch (_) {
      ok = false;
    }
    document.body.removeChild(area);
    return ok;
  }

  if (itemsElement) {
    itemsElement.addEventListener("click", async (event) => {
      const button = event.target.closest("[data-copy-target]");
      if (!button) return;
      const target = document.getElementById(button.dataset.copyTarget);
      if (!target) return;
      const original = button.textContent;
      const ok = await copyText(target.textContent || "");
      button.textContent = ok ? (t.copied || "Copied") : (t.copyFailed || "Could not copy.");
      window.setTimeout(() => {
        button.textContent = original;
      }, 1600);
    });
  }

  function uploadFiles(files) {
    const selected = Array.from(files || []);
    if (selected.length === 0) return;
    if (maxBytes > 0 && selected.some((file) => file.size > maxBytes)) {
      setStatus(uploadStatus, t.tooLarge || "The file is larger than the 2 GB limit.", "error");
      return;
    }

    const formData = new FormData();
    for (const file of selected) {
      formData.append("file", file, file.name);
    }

    const request = new XMLHttpRequest();
    request.open("POST", "upload?json=1");
    request.responseType = "json";

    if (uploadProgress && uploadProgressBar) {
      uploadProgress.hidden = false;
      uploadProgressBar.style.width = "0%";
    }
    setStatus(uploadStatus, t.uploading || "Uploading…", null);

    request.upload.addEventListener("progress", (event) => {
      if (!event.lengthComputable || !uploadProgressBar) return;
      const percent = Math.max(1, Math.round((event.loaded / event.total) * 100));
      uploadProgressBar.style.width = percent + "%";
    });

    request.addEventListener("load", () => {
      let data = request.response;
      if (!data) {
        try {
          data = JSON.parse(request.responseText || "{}");
        } catch (_) {
          data = {};
        }
      }
      if (request.status >= 200 && request.status < 300 && data && data.ok) {
        setStatus(uploadStatus, t.uploadDone || "Uploaded", "success");
        if (uploadProgressBar) uploadProgressBar.style.width = "100%";
        window.setTimeout(() => {
          if (uploadProgress) uploadProgress.hidden = true;
        }, 700);
        if (fileInput) fileInput.value = "";
        refreshItems();
      } else {
        const message = data && data.error ? (t.uploadError || "Upload failed") + " " + data.error : (t.uploadError || "Upload failed");
        setStatus(uploadStatus, message, "error");
        if (uploadProgress) uploadProgress.hidden = true;
      }
    });

    request.addEventListener("error", () => {
      setStatus(uploadStatus, t.uploadError || "Upload failed", "error");
      if (uploadProgress) uploadProgress.hidden = true;
    });

    request.send(formData);
  }

  if (uploadForm && fileInput) {
    uploadForm.addEventListener("submit", (event) => {
      event.preventDefault();
      uploadFiles(fileInput.files);
    });

    fileInput.addEventListener("change", () => {
      uploadFiles(fileInput.files);
    });
  }

  if (dropzone) {
    const activate = (event) => {
      event.preventDefault();
      event.stopPropagation();
      dropzone.classList.add("dragging");
    };
    const deactivate = (event) => {
      event.preventDefault();
      event.stopPropagation();
      dropzone.classList.remove("dragging");
    };
    dropzone.addEventListener("dragenter", activate);
    dropzone.addEventListener("dragover", activate);
    dropzone.addEventListener("dragleave", deactivate);
    dropzone.addEventListener("drop", (event) => {
      deactivate(event);
      if (event.dataTransfer) uploadFiles(event.dataTransfer.files);
    });
  }

  document.addEventListener("dragover", (event) => event.preventDefault());
  document.addEventListener("drop", (event) => {
    event.preventDefault();
    if (dropzone && dropzone.contains(event.target)) return;
    if (event.dataTransfer && event.dataTransfer.files && event.dataTransfer.files.length > 0) {
      uploadFiles(event.dataTransfer.files);
    }
  });

  if (textForm && textInput) {
    textForm.addEventListener("submit", async (event) => {
      event.preventDefault();
      const text = textInput.value.trim();
      if (!text) {
        setStatus(textStatus, t.textEmpty || "Enter some text first.", "error");
        return;
      }
      setStatus(textStatus, "", null);
      try {
        const response = await fetch("text?json=1", {
          method: "POST",
          headers: { "Content-Type": "application/x-www-form-urlencoded;charset=UTF-8" },
          body: new URLSearchParams({ text }).toString(),
        });
        const data = await response.json().catch(() => ({}));
        if (response.ok && data.ok) {
          setStatus(textStatus, t.sent || "Sent to the computer clipboard", "success");
          textInput.value = "";
        } else {
          setStatus(textStatus, t.sendError || "Could not send the text", "error");
        }
      } catch (_) {
        setStatus(textStatus, t.sendError || "Could not send the text", "error");
      }
    });
  }

  refreshItems();
  startPolling();
})();
