// Every call to reka-admin's same-origin proxies: /api/admin/v1 for the
// console, /api/seller/v1 for the seller page. A failure is
// always an error object { status, code, message, action }, never a raw
// response, so pages render it with ErrorNote and never parse text.

const ADMIN = "/api/admin/v1";
const SELLER = "/api/seller/v1";

/** Shape any failure. Exported for tests. */
export function toError(status, body) {
  const message = typeof body?.message === "string" && body.message ? body.message : null;
  const action = typeof body?.action === "string" && body.action ? body.action : null;
  if (status === 0) {
    return {
      status,
      code: "offline",
      message: "The admin server did not answer.",
      action: "Check that reka-admin is running, then try again.",
    };
  }
  return {
    status,
    code: typeof body?.code === "string" ? body.code : "http_" + status,
    message: message ?? `The request failed with HTTP ${status}.`,
    action: action ?? "Try again. If it keeps failing, check the reka-api logs.",
  };
}

/** True when the session is gone and the user must use the keyed login URL. */
export function signedOut(error) {
  return error?.status === 401;
}

/** A call to the admin console's API. */
export function api(path, options) {
  return request(ADMIN + path, options);
}

/**
 * True for a page on the seller side: `/seller` and anything under
 * `/seller/`. An exact match, not a prefix: the admin's own Sellers page is
 * `/sellers`, and a prefix check sent it to the seller home (issue #17).
 */
export function isSellerPath(path) {
  return path === "/seller" || path.startsWith("/seller/");
}

/** A call to the seller page's API. */
export function sellerApi(path, options) {
  return request(SELLER + path, options);
}

async function request(url, { method = "GET", body } = {}) {
  let response;
  try {
    response = await fetch(url, {
      method,
      credentials: "same-origin",
      headers: body === undefined ? { Accept: "application/json" } : {
        Accept: "application/json",
        "Content-Type": "application/json",
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw toError(0, null);
  }
  if (response.status === 204) return null;
  let data = null;
  try {
    data = await response.json();
  } catch {
    data = null;
  }
  if (!response.ok) throw toError(response.status, data);
  return data;
}
