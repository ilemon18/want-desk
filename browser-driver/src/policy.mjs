export function requireSafe(ok, code = "denied") {
  if (!ok) throw Object.assign(new Error(code), { code });
}
export function web(value) {
  const url = new URL(value);
  requireSafe(
    ["http:", "https:"].includes(url.protocol) &&
      !url.username &&
      !url.password,
  );
  return url;
}
// Runs in the frame. Never return input values, including in labels.
export function describe(el) {
  const tag = el.localName,
    type = el.type;
  const label =
    el.getAttribute("aria-label") ||
    el.labels?.[0]?.innerText ||
    el.placeholder ||
    (tag !== "textarea" && !el.isContentEditable && el.innerText) ||
    el.title ||
    "";
  const hint = [
    label,
    el.id,
    el.name,
    el.autocomplete,
    el.placeholder,
    el.labels?.[0]?.innerText,
    el.title,
    el.getAttribute("aria-describedby"),
  ].join(" ");
  if (
    /pass(word|code)|pwd|otp|one.time|cc-|cvv|cvc|card.?number|credit.?card|security.?code|verification.?code|pin.?code|credit|debit|payment|auth.?code|card.?no|expir(y|ation)|csc|iban|银行卡|信用卡|口令|动态码|密码|验证码|支付|卡号|有效期|安全码/i.test(
      hint,
    ) ||
    type === "password" ||
    !el.isConnected ||
    !el.getClientRects().length ||
    getComputedStyle(el).visibility !== "visible"
  )
    return null;
  const role =
    el.getAttribute("role") ||
    { a: "link", button: "button", textarea: "textbox", select: "combobox" }[
      tag
    ] ||
    (tag === "input" && ["text", "search", "email", "url"].includes(type)
      ? "textbox"
      : type) ||
    tag;
  return {
    role,
    name: label.trim().slice(0, 96),
    tag,
    type,
    enabled:
      !el.disabled &&
      !el.readOnly &&
      el.getAttribute("aria-disabled") !== "true",
    editable:
      tag === "textarea" ||
      (tag === "input" && ["text", "search", "email", "url"].includes(type)),
    checked: el.checked,
  };
}
