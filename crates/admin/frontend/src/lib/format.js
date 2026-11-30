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

/** Sen as "RM 20" or "RM 20.50". */
export function rm(sen) {
  if (typeof sen !== "number" || !Number.isFinite(sen)) return "-";
  const whole = Math.floor(sen / 100);
  const cents = sen % 100;
  return cents ? `RM ${whole}.${String(cents).padStart(2, "0")}` : `RM ${whole}`;
}

/** "20" or "20.50" ringgit typed in a form, as sen. Null when it is not a price. */
export function toSen(text) {
  const t = String(text ?? "").trim();
  if (!/^\d{1,6}(\.\d{1,2})?$/.test(t)) return null;
  const [whole, part = ""] = t.split(".");
  return +whole * 100 + +part.padEnd(2, "0");
}

const fail = (message, action) => ({ status: 400, code: "invalid", message, action });
const whole = (v) => /^\d+$/.test(String(v ?? "").trim());

/**
 * Check the add-or-edit seller form. `editing` allows an empty password,
 * which keeps the current one.
 */
export function validateSeller({ username, name, password, price, cap }, { editing = false } = {}) {
  if (!editing && !/^[a-z0-9._-]{3,32}$/.test(String(username ?? "").trim().toLowerCase())) {
    return fail("The username must be 3 to 32 letters, digits, dots, dashes or underscores.", "For example \"ali_store\".");
  }
  const n = String(name ?? "").trim();
  if (!n || n.length > 60) return fail("Give the seller a name of up to 60 characters.", "For example their Discord name.");
  const p = String(password ?? "");
  if ((!editing || p) && (p.length < 10 || p.length > 200)) {
    return fail("The password must be 10 to 200 characters.", "Use a long random password and send it to the seller privately.");
  }
  if (toSen(price) === null) return fail("Type the price per key in RM.", "For example 20, or 0 for a free seller.");
  if (String(cap ?? "").trim() !== "" && (!whole(cap) || +cap < 1 || +cap > 10000)) {
    return fail("The monthly cap must be 1 to 10,000 keys.", "Leave it empty for no cap.");
  }
  return null;
}

/** Check a top-up: how many keys, and what was paid. */
export function validateTopup({ keys, paid }) {
  if (!whole(keys) || +keys < 1 || +keys > 1000) return fail("Add 1 to 1000 keys.", "Type a whole number.");
  if (toSen(paid) === null) return fail("Type what the seller paid, in RM.", "For example 200 for 10 keys at RM 20.");
  return null;
}

/** Check the seller's make-keys form. */
export function validateMake({ label, count }) {
  const l = String(label ?? "").trim();
  if (!l) return fail("Write who the key is for.", "For example the buyer's Discord name.");
  if (l.length > 100) return fail("That is too long.", "Use 100 characters or fewer.");
  if (!whole(count) || +count < 1 || +count > 10) return fail("You can make 1 to 10 keys at a time.", "Type a whole number.");
  return null;
}

/** What still limits a seller, in words. */
export function limitText(s) {
  if (!s) return "";
  const keys = (n) => `${n} key${n === 1 ? "" : "s"}`;
  const parts = [];
  if (!s.free) parts.push(`${keys(s.balance)} paid for`);
  if (s.monthly_cap) parts.push(`${s.made_this_month} of ${s.monthly_cap} made this month`);
  if (!parts.length) return "No limit";
  return parts.join(", ");
}

/** Check the seller's choose-a-password form. */
export function validatePasswordChange({ current, next, again }) {
  if (!String(current ?? "")) return fail("Type your current password.", "It is the one you signed in with.");
  const n = String(next ?? "");
  if (n.length < 10 || n.length > 200) {
    return fail("The new password must be 10 to 200 characters.", "A short sentence is easy to remember and hard to guess.");
  }
  if (n === current) return fail("The new password is the same as the old one.", "Choose a password the admin does not know.");
  if (n !== again) return fail("The two new passwords are different.", "Type the same new password in both boxes.");
  return null;
}
