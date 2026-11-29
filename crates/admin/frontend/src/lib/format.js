// Dates and labels for the tables. Pure functions, unit-tested.

/** Unix seconds as "29 Nov 2026", or "-" when missing. */
export function day(seconds) {
  if (typeof seconds !== "number" || !Number.isFinite(seconds)) return "-";
  return new Date(seconds * 1000).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

/** Unix seconds as "29 Nov 2026, 14:05", or "-". */
export function moment(seconds) {
  if (typeof seconds !== "number" || !Number.isFinite(seconds)) return "-";
  return new Date(seconds * 1000).toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** "Name <email>", the email alone, or "-". */
export function who(row) {
  if (row?.name && row?.email) return `${row.name} <${row.email}>`;
  return row?.email || row?.name || (row?.redeemed_at ? "(deleted account)" : "-");
}

/** When a key's activation ends. */
export function expiry(row) {
  if (row?.expires_at) return day(row.expires_at);
  if (row?.valid_days && !row?.redeemed_at) return `${row.valid_days} days after use`;
  return "Never";
}

/** Check the create form before sending. Returns an error or null. */
export function validateCreate({ label, count, days, devices }) {
  const fail = (message, action) => ({ status: 400, code: "invalid", message, action });
  if (!String(label ?? "").trim()) {
    return fail("Give the keys a label.", "For example \"Discord giveaway\". It shows in the key list.");
  }
  if (String(label).trim().length > 100) return fail("The label is too long.", "Use 100 characters or fewer.");
  const whole = (v) => /^\d+$/.test(String(v ?? "").trim());
  if (!whole(count) || +count < 1 || +count > 500) return fail("Count must be 1 to 500.", "Type a whole number.");
  if (String(days ?? "").trim() !== "" && (!whole(days) || +days < 1 || +days > 36500)) {
    return fail("Days must be 1 to 36500.", "Leave it empty for keys that never expire.");
  }
  if (!whole(devices) || +devices < 1 || +devices > 50) return fail("PCs must be 1 to 50.", "Type a whole number.");
  return null;
}

/** Check a ban reason. The user sees it in the app. */
export function validateReason(reason) {
  const text = String(reason ?? "").trim();
  if (!text) {
    return { status: 400, code: "invalid", message: "Give a reason for the ban.", action: "The user sees it in the app, for example \"Key shared with other players\"." };
  }
  if (text.length > 200) return { status: 400, code: "invalid", message: "The reason is too long.", action: "Use 200 characters or fewer." };
  return null;
}

/** What a sharing alert means, in words. */
export function alertText(kind) {
  if (kind === "second_pc") return "Used on a second PC";
  if (kind === "copied_session") return "Sign-in copied to another PC";
  return kind;
}
