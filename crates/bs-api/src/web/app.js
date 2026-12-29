const TAG_ALPHABET = "0289PYLQGRJCUV";
const FALLBACK_DISCLAIMER = "This content is not affiliated with, endorsed, sponsored, or specifically approved by Supercell and Supercell is not responsible for it. See Supercell's Fan Content Policy.";
const STEP_LABELS = {
  PowerTo7Gadget: "Power 7 + Gadget",
  PowerTo9StarPower: "Power 9 + Star Power",
  PowerTo11HyperCharge: "Power 11 + Hyper Charge",
  MissingGadget: "Unlock Gadget",
  MissingStarPower: "Unlock Star Power",
  MissingGears: "Complete Gears",
  MissingHyperCharge: "Unlock Hyper Charge",
  Buffies: "Add Buffies",
  RankedReady: "Ranked Ready (P11)",
};

const state = {
  tag: null,
  health: null,
  metadata: {},
  mapsPool: "ranked",
  mapsMode: "",
  planStrategy: "resource_efficiency",
};
const failedIconIds = new Set();
const MODE_LABELS = {
  gemGrab: "Gem Grab",
  brawlBall: "Brawl Ball",
  heist: "Heist",
  bounty: "Bounty",
  hotZone: "Hot Zone",
  knockout: "Knockout",
};
const RANKED_MODES = [
  ["gemGrab", "Gem Grab"],
  ["brawlBall", "Brawl Ball"],
  ["heist", "Heist"],
  ["bounty", "Bounty"],
  ["hotZone", "Hot Zone"],
  ["knockout", "Knockout"],
];

function modeLabel(mode) {
  return MODE_LABELS[mode] || String(mode || "");
}

function byId(id) {
  return document.getElementById(id);
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined && text !== null) {
    node.textContent = String(text);
  }
  return node;
}

function td(content, className) {
  const cell = el("td", className, "");
  if (content instanceof Node) {
    cell.replaceChildren(content);
  } else if (content !== undefined && content !== null) {
    cell.textContent = String(content);
  }
  return cell;
}

function badge(className, text) {
  return el("span", className, text);
}

function brawlerInitials(name) {
  const tokens = String(name || "")
    .trim()
    .split(/[^A-Za-z0-9]+/)
    .filter(Boolean);
  if (!tokens.length) {
    return "?";
  }
  if (tokens.length === 1) {
    return tokens[0].slice(0, 2).toUpperCase();
  }
  return `${tokens[0][0]}${tokens[1][0]}`.toUpperCase();
}

function createBrawlerIdentity(name, brawlerId, isRated) {
  const wrapper = el("div", "brawler-identity");
  const initials = brawlerInitials(name);
  const avatar = el("span", "brawler-avatar");
  avatar.setAttribute("data-brawler-id", String(brawlerId ?? ""));
  if (Number.isInteger(brawlerId) && brawlerId > 0 && !failedIconIds.has(brawlerId)) {
    const img = document.createElement("img");
    img.className = "brawler-avatar-img";
    img.src = "/api/v1/brawlers/" + String(brawlerId) + "/icon";
    img.alt = "";
    img.loading = "lazy";
    img.decoding = "async";
    img.addEventListener(
      "error",
      () => {
        failedIconIds.add(brawlerId);
        avatar.replaceChildren(document.createTextNode(initials));
        avatar.classList.add("brawler-avatar-fallback");
      },
      { once: true }
    );
    avatar.replaceChildren(img);
  } else {
    avatar.textContent = initials;
    avatar.classList.add("brawler-avatar-fallback");
  }
  const text = el("div", "brawler-text");
  const label = el("span", "brawler-name", name);
  text.replaceChildren(label);
  const metadata = state.metadata[String(brawlerId)];
  if (metadata && typeof metadata === "object") {
    const className = typeof metadata["class"] === "string" ? metadata["class"].trim() : "";
    const rarity = typeof metadata.rarity === "string" ? metadata.rarity.trim() : "";
    const subtitleParts = [];
    if (className) {
      subtitleParts.push(className);
    }
    if (rarity) {
      subtitleParts.push(rarity);
    }
    if (subtitleParts.length) {
      text.replaceChildren(
        label,
        el("span", "brawler-subtitle", subtitleParts.join(" · "))
      );
    }
  }
  wrapper.replaceChildren(avatar, text);
  return wrapper;
}

function normalizeTag(raw) {
  let value = String(raw || "").trim().toUpperCase();
  if (value.startsWith("#")) {
    value = value.slice(1);
  }
  if (!value.length) {
    return null;
  }
  for (const ch of value) {
    if (!TAG_ALPHABET.includes(ch)) {
      return null;
    }
  }
  return value;
}

function stepLabel(step) {
  return STEP_LABELS[step] || String(step || "");
}

function setStatus(message, isError) {
  const node = byId("status-message");
  if (!node) {
    return;
  }
  node.textContent = message;
  node.classList.toggle("error", Boolean(isError));
}

async function fetchJson(url) {
  const response = await fetch(url, { headers: { Accept: "application/json" } });
  let data = null;
  try {
    data = await response.json();
  } catch (_) {
    data = null;
  }
  if (!response.ok) {
    const message = data && typeof data.error === "string"
      ? data.error
      : `Request failed with HTTP ${response.status}`;
    throw new Error(message);
  }
  return data;
}

function buildTable(headers, rows) {
  const table = el("table", "data-table");
  const thead = el("thead");
  const headRow = el("tr");
  const headCells = headers.map((header) => {
    return el("th", header.numeric ? "num" : "", header.label);
  });
  headRow.replaceChildren(...headCells);
  thead.replaceChildren(headRow);

  const tbody = el("tbody");
  const bodyRows = rows.map((cells) => {
    const row = el("tr");
    row.replaceChildren(...cells);
    return row;
  });
  tbody.replaceChildren(...bodyRows);
  table.replaceChildren(thead, tbody);

  const wrapper = el("div", "table-wrap");
  wrapper.replaceChildren(table);
  return wrapper;
}

function budgetPill(recommendation, hasBudget) {
  const ok = hasBudget ? Boolean(recommendation.affordable_now) : true;
  return badge(ok ? "pill ok" : "pill save", ok ? "[OK]" : "[Save]");
}

function renderRankedReadiness(summary) {
  const card = el("section", "ranked-readiness-card");
  const p11Count = Number(summary.p11_count || 0);
  const diamondTarget = Number(summary.diamond_target || 12);
  const header = el("div", "readiness-header");
  header.replaceChildren(
    el("p", "readiness-title", "Ranked Readiness"),
    badge("pill ok", `${p11Count} / ${diamondTarget} Power 11`)
  );

  const progress = document.createElement("progress");
  progress.className = "readiness-progress";
  progress.max = diamondTarget > 0 ? diamondTarget : 12;
  progress.value = Math.min(p11Count, progress.max);
  progress.setAttribute(
    "aria-label",
    `${p11Count} of ${diamondTarget} Power 11 brawlers`
  );

  const modeRow = el("div", "mode-chip-row");
  const coverage = Array.isArray(summary.mode_coverage) ? summary.mode_coverage : [];
  const byMode = {};
  coverage.forEach((entry) => {
    if (entry && typeof entry.mode === "string") {
      byMode[entry.mode] = entry;
    }
  });
  RANKED_MODES.forEach(([mode, label]) => {
    const entry = byMode[mode] || {};
    const ready = Number(entry.ready_p11_count || 0);
    const covered = ready >= 1;
    const chip = badge(
      `mode-chip ${covered ? "covered" : "missing"}`,
      `${label} · ${ready}`
    );
    chip.setAttribute("data-mode", mode);
    chip.setAttribute("data-covered", covered ? "true" : "false");
    chip.title = covered ? `${ready} Power 11 ready` : "No Power 11 ready";
    modeRow.append(chip);
  });

  const modesCovered = Number(summary.modes_covered || 0);
  const totalModes = Number(summary.total_ranked_modes || RANKED_MODES.length);
  const meta = el(
    "p",
    "readiness-meta",
    `${modesCovered} of ${totalModes} modes covered`
  );
  card.replaceChildren(header, progress, modeRow, meta);
  return card;
}

function reasonChips(reasons) {
  const wrapper = el("div", "reason-chips");
  if (!Array.isArray(reasons) || !reasons.length) {
    return wrapper;
  }
  reasons.forEach((reason) => {
    if (typeof reason === "string" && reason.trim()) {
      wrapper.append(badge("reason-chip", reason.trim()));
    }
  });
  return wrapper;
}

function renderPlan(data) {
  const container = byId("plan-content");
  if (!container) {
    return;
  }
  const nodes = [];
  const player = data.player || {};
  const budget = data.budget || {};
  const ratedCount = Number(data.rated_count || 0);
  const unratedCount = Number(data.unrated_count || 0);
  const recommendations = Array.isArray(data.recommendations) ? data.recommendations : [];
  const strategy = typeof data.strategy === "string"
    ? data.strategy
    : state.planStrategy;
  const rankedActive = strategy === "ranked_efficiency";

  let summary = `Player ${player.name || "Unknown"} (#${player.player_tag || ""}) · ${ratedCount} rated`;
  if (unratedCount > 0) {
    summary += ` · ${unratedCount} unrated`;
  }
  const totalSteps = Number(data.total_steps || 0);
  if (totalSteps > recommendations.length) {
    summary += ` · showing ${recommendations.length} of ${totalSteps}`;
  }
  nodes.push(el("p", "result-meta", summary));

  if (
    rankedActive
    && data.ranked_summary
    && typeof data.ranked_summary === "object"
    && !Array.isArray(data.ranked_summary)
  ) {
    nodes.push(renderRankedReadiness(data.ranked_summary));
  }

  const countBanner = byId("plan-count-banner");
  if (countBanner) {
    const modeLabel = budget.include_unrated === false ? "Rated Only" : "Show All";
    countBanner.textContent = `${ratedCount} rated · ${unratedCount} unrated · ${modeLabel}`;
  }

  if (!recommendations.length) {
    nodes.push(el("p", "empty-state", "No upgrade recommendations returned for this account."));
    container.replaceChildren(...nodes);
    return;
  }

  const hasBudget = (budget.coins !== null && budget.coins !== undefined)
    || (budget.pp !== null && budget.pp !== undefined);

  const headers = [
    { label: "#", numeric: true },
    { label: "Brawler", numeric: false },
    { label: "Tier", numeric: false },
    { label: "Milestone", numeric: false },
    { label: "Reasons", numeric: false },
    { label: "Power", numeric: true },
    { label: "Coins", numeric: true },
    { label: "PP", numeric: true },
    { label: "ROI", numeric: true },
    { label: "Budget", numeric: false },
  ];
  const rows = recommendations.map((rec, index) => {
    const tier = String(rec.tier || "D");
    const isRated = rec.is_rated !== false;
    const identity = createBrawlerIdentity(rec.brawler_name, rec.brawler_id, isRated);
    const tierCell = isRated
      ? badge(`tier-badge tier-${tier}`, tier)
      : badge("pill unrated", "Unrated");
    return [
      td(String(index + 1), "num"),
      td(identity),
      td(tierCell),
      td(stepLabel(rec.step)),
      td(reasonChips(rec.reasons), "reasons-cell"),
      td(`${rec.current_power} → ${rec.target_power}`, "num"),
      td(String(rec.coin_cost), "num"),
      td(String(rec.pp_cost), "num"),
      td(Number(rec.roi_score).toFixed(6), "num"),
      td(budgetPill(rec, hasBudget)),
    ];
  });

  nodes.push(buildTable(headers, rows));
  container.replaceChildren(...nodes);
}

function pickCard(pick, statusClass, statusText, isUnlock) {
  const card = el("article", isUnlock ? "pick-card unlock" : "pick-card");
  const header = el("div", "pick-header");
  const identity = createBrawlerIdentity(pick.brawler_name, pick.brawler_id, true);
  const tier = String(pick.my_tier || "D");
  const badges = el("div", "pick-badges");
  badges.replaceChildren(
    badge(`tier-badge tier-${tier}`, `My Tier ${tier}`),
    badge(`pill ${statusClass}`, statusText)
  );
  header.replaceChildren(identity, badges);
  const stats = el(
    "p",
    "pick-stats",
    `Power ${pick.power_level} · Fit ${Number(pick.fit_score).toFixed(3)} · Readiness ${Number(pick.readiness).toFixed(3)} · Account fit ${Number(pick.account_fit).toFixed(3)}`
  );
  card.replaceChildren(header, stats);
  return card;
}

function warningCallout(warnings) {
  const callout = el("div", "warning-callout");
  const title = el("p", "warning-title", "Underleveled Top Pick");
  const list = el("ul", "warning-list");
  const items = warnings.map((warning) => {
    const message = warning && typeof warning.message === "string"
      ? warning.message
      : `${warning && warning.brawler_name ? warning.brawler_name : "Unknown brawler"} · Power ${warning && warning.current_power !== undefined ? warning.current_power : "?"}`;
    return el("li", "", message);
  });
  list.replaceChildren(...items);
  callout.replaceChildren(title, list);
  return callout;
}

function unownedPicksLine(unowned) {
  if (!Array.isArray(unowned) || !unowned.length) {
    return null;
  }
  const names = unowned
    .filter((pick) => pick && pick.brawler_name)
    .map((pick) => `${pick.brawler_name} (${Math.round(Number(pick.score || 0) * 100)}%)`);
  if (!names.length) {
    return null;
  }
  return el("p", "unowned-picks", `Unowned top picks: ${names.join(" · ")}`);
}

function renderModeSummaries(summaries) {
  const section = el("section", "mode-summary-strip");
  const heading = el("p", "group-title", "Best in Mode");
  const list = el("div", "mode-summary-list");
  const cards = summaries.map((summary) => {
    const card = el("article", "mode-summary-card");
    const header = el("div", "mode-summary-header");
    const title = el("span", "mode-summary-title", modeLabel(summary.mode));
    const count = el("span", "mode-summary-count", `${summary.map_count} maps`);
    header.replaceChildren(title, count);

    const picks = el("ul", "mode-pick-list");
    const topPicks = Array.isArray(summary.top_picks) ? summary.top_picks : [];
    const items = topPicks.map((pick) => {
      const item = el("li", "mode-pick-item");
      const name = el("span", "mode-pick-name", pick.brawler_name);
      const badges = el("span", "mode-pick-badges");
      if (pick.meta_tier) {
        const tier = String(pick.meta_tier);
        badges.append(badge(`tier-badge tier-${tier}`, tier));
      }
      if (pick.ranked_ready) {
        badges.append(badge("pill ok", "P11 Ready"));
      } else if (pick.owned_power !== null && pick.owned_power !== undefined) {
        badges.append(badge("pill neutral", `Power ${pick.owned_power}`));
      } else {
        badges.append(badge("pill neutral", "Unowned"));
      }
      item.replaceChildren(name, badges);
      return item;
    });
    picks.replaceChildren(...items);
    card.replaceChildren(header, picks);
    return card;
  });
  list.replaceChildren(...cards);
  section.replaceChildren(heading, list);
  return section;
}

function renderMaps(data) {
  const container = byId("maps-content");
  if (!container) {
    return;
  }
  const maps = Array.isArray(data.maps) ? data.maps : [];
  const summaries = Array.isArray(data.mode_summaries) ? data.mode_summaries : [];
  const nodes = [];
  if (summaries.length) {
    nodes.push(renderModeSummaries(summaries));
  }
  if (!maps.length) {
    nodes.push(el("p", "empty-state", "No maps match the current filters."));
    container.replaceChildren(...nodes);
    return;
  }

  const cards = maps.map((map) => {
    const card = el("article", "map-card");
    const header = el("div", "map-header");
    const title = el("h3", "map-title", map.map_name);
    const mode = badge("mode-pill", modeLabel(map.mode));
    header.replaceChildren(title, mode);

    const body = el("div", "map-body");
    const bodyChildren = [];
    const readyGroup = el("div", "pick-group");
    const readyTitle = el("p", "group-title", "Ready now");
    const readyList = el("div", "pick-list");
    const picks = Array.isArray(map.picks) ? map.picks : [];
    const readyCards = picks.map((pick) => pickCard(pick, "ready", "Ready", false));
    if (readyCards.length) {
      readyList.replaceChildren(...readyCards);
    } else {
      readyList.replaceChildren(el("p", "empty-state", "No ready picks for this map."));
    }
    readyGroup.replaceChildren(readyTitle, readyList);
    bodyChildren.push(readyGroup);

    if (map.upgrade_target) {
      const unlockGroup = el("div", "pick-group");
      const unlockTitle = el("p", "group-title", "Unlock target");
      const unlockList = el("div", "pick-list");
      unlockList.replaceChildren(pickCard(map.upgrade_target, "unlock", "Unlock", true));
      unlockGroup.replaceChildren(unlockTitle, unlockList);
      bodyChildren.push(unlockGroup);
    }

    const warnings = Array.isArray(map.underleveled_warnings) ? map.underleveled_warnings : [];
    if (warnings.length) {
      bodyChildren.push(warningCallout(warnings));
    }
    const unowned = unownedPicksLine(map.unowned_top_picks);
    if (unowned) {
      bodyChildren.push(unowned);
    }
    body.replaceChildren(...bodyChildren);

    card.replaceChildren(header, body);
    return card;
  });

  const list = el("div", "map-list");
  list.replaceChildren(...cards);
  nodes.push(list);
  container.replaceChildren(...nodes);
}

function renderActive(data) {
  const container = byId("active-content");
  if (!container) {
    return;
  }
  const events = Array.isArray(data.events) ? data.events : [];
  if (!events.length) {
    container.replaceChildren(el("p", "empty-state", "No active events returned by the rotation source."));
    return;
  }

  const cards = events.map((event) => {
    const card = el("article", "event-card");
    const header = el("div", "event-header");
    const title = el("h3", "event-title", event.map_name);
    const metaPill = badge(
      event.in_meta ? "pill in-meta" : "pill not-in-meta",
      event.in_meta ? "In meta" : "Not in meta"
    );
    header.replaceChildren(title, metaPill);

    const mode = el("span", "mode-pill", event.mode);
    const windows = el("ul", "window-list");
    const windowItems = (Array.isArray(event.windows) ? event.windows : []).map((window) => {
      return el("li", "", `${window.start_time} → ${window.end_time}`);
    });
    windows.replaceChildren(...windowItems);
    card.replaceChildren(header, mode, windows);
    return card;
  });

  const list = el("div", "event-list");
  list.replaceChildren(...cards);
  container.replaceChildren(list);
}

async function fetchPlan(tag) {
  const params = new URLSearchParams();
  const coins = byId("coins-input").value.trim();
  const pp = byId("pp-input").value.trim();
  const ppWeight = byId("pp-weight").value.trim();
  if (coins !== "") {
    params.set("coins", coins);
  }
  if (pp !== "") {
    params.set("pp", pp);
  }
  params.set("coin_weight", "1.0");
  params.set("pp_weight", ppWeight === "" ? "2.0" : ppWeight);
  params.set("include_buffies", byId("include-buffies").checked ? "true" : "false");
  params.set("include_unrated", byId("include-unrated").checked ? "true" : "false");
  params.set("top", "0");
  params.set(
    "strategy",
    state.planStrategy === "ranked_efficiency"
      ? "ranked_efficiency"
      : "resource_efficiency"
  );
  const encoded = encodeURIComponent(`#${tag}`);
  return fetchJson(`/api/v1/players/${encoded}/plan?${params.toString()}`);
}

async function fetchMaps(tag) {
  const params = new URLSearchParams();
  params.set("pool", state.mapsPool === "all" ? "all" : "ranked");
  if (state.mapsMode) {
    params.set("mode", state.mapsMode);
  }
  params.set("top", "3");
  params.set("active_only", byId("active-only").checked ? "true" : "false");
  const encoded = encodeURIComponent(`#${tag}`);
  return fetchJson(`/api/v1/players/${encoded}/maps?${params.toString()}`);
}

function updateUrl(tag) {
  const url = new URL(window.location.href);
  url.search = "";
  url.searchParams.set("tag", tag);
  if (state.planStrategy === "ranked_efficiency") {
    url.searchParams.set("strategy", "ranked_efficiency");
  }
  window.history.replaceState(null, "", url.toString());
}

async function loadActive() {
  try {
    const data = await fetchJson("/api/v1/events/active");
    renderActive(data);
  } catch (error) {
    const container = byId("active-content");
    if (container) {
      container.replaceChildren(el("p", "empty-state", error.message || "Could not load active events."));
    }
  }
}

async function analyzeTag(tag) {
  state.tag = tag;
  const tagInput = byId("tag-input");
  if (tagInput) {
    tagInput.value = `#${tag}`;
  }
  updateUrl(tag);
  setStatus(`Analyzing #${tag}…`, false);
  try {
    const [plan, maps] = await Promise.all([fetchPlan(tag), fetchMaps(tag)]);
    renderPlan(plan);
    renderMaps(maps);
    setStatus(`Loaded upgrade order and map picks for #${tag}.`, false);
  } catch (error) {
    setStatus(error.message || "Analysis failed.", true);
  }
}

async function refreshMaps() {
  if (!state.tag) {
    return;
  }
  try {
    const data = await fetchMaps(state.tag);
    renderMaps(data);
  } catch (error) {
    setStatus(error.message || "Could not refresh map picks.", true);
  }
}

async function refreshPlan() {
  if (!state.tag) {
    return;
  }
  try {
    const data = await fetchPlan(state.tag);
    renderPlan(data);
  } catch (error) {
    setStatus(error.message || "Could not refresh upgrade order.", true);
  }
}

function syncStrategyButtons() {
  document.querySelectorAll("[data-strategy]").forEach((button) => {
    const active = button.dataset.strategy === state.planStrategy;
    button.classList.toggle("active", active);
    button.setAttribute("aria-pressed", active ? "true" : "false");
  });
}

function setPlanStrategy(strategy) {
  state.planStrategy = strategy === "ranked_efficiency"
    ? "ranked_efficiency"
    : "resource_efficiency";
  syncStrategyButtons();
  if (state.tag) {
    updateUrl(state.tag);
    refreshPlan();
  }
}

function activateTab(tab) {
  const buttons = document.querySelectorAll(".tab-button");
  buttons.forEach((button) => {
    const active = button.dataset.tab === tab;
    button.classList.toggle("active", active);
    button.setAttribute("aria-selected", active ? "true" : "false");
  });
  ["upgrade", "maps", "active"].forEach((name) => {
    const panel = byId(`panel-${name}`);
    if (!panel) {
      return;
    }
    const active = name === tab;
    panel.hidden = !active;
    panel.classList.toggle("is-hidden", !active);
  });
  if (tab === "active") {
    loadActive();
  }
}

async function copyShareLink() {
  const tag = normalizeTag(byId("tag-input").value) || state.tag;
  if (!tag) {
    setStatus("Enter a valid player tag before copying a share link.", true);
    return;
  }
  const url = new URL(window.location.href);
  url.search = "";
  url.searchParams.set("tag", tag);
  if (state.planStrategy === "ranked_efficiency") {
    url.searchParams.set("strategy", "ranked_efficiency");
  }
  const shareUrl = url.toString();
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      await navigator.clipboard.writeText(shareUrl);
    } else {
      window.prompt("Copy share link:", shareUrl);
    }
    const button = byId("share-button");
    if (button) {
      button.textContent = "Copied";
      window.setTimeout(() => {
        button.textContent = "Copy Share Link";
      }, 1600);
    }
  } catch (_) {
    setStatus(`Copy failed. Share URL: ${shareUrl}`, true);
  }
}

async function loadBrawlerMetadata() {
  try {
    const data = await fetchJson("/api/v1/brawlers/metadata");
    if (data && data.brawlers && typeof data.brawlers === "object" && !Array.isArray(data.brawlers)) {
      state.metadata = data.brawlers;
    }
  } catch (_) {
    state.metadata = {};
  }
}

async function loadHealth() {
  try {
    const data = await fetchJson("/api/v1/health");
    state.health = data;
    const footer = byId("disclaimer-footer");
    if (footer) {
      footer.textContent = data.disclaimer || FALLBACK_DISCLAIMER;
    }
    const summary = byId("catalog-summary");
    if (summary) {
      const rankedMaps = Number(data.ranked_map_count || 0);
      const rankedPart = data.ranked_season !== null && data.ranked_season !== undefined
        ? `${rankedMaps} Ranked maps (Season ${data.ranked_season})`
        : `${rankedMaps} Ranked maps`;
      summary.textContent = `${data.meta_brawler_count} brawlers · ${data.meta_map_count} maps · ${rankedPart} · cache ${data.player_cache_ttl_secs}s / ${data.events_cache_ttl_secs}s`;
    }
  } catch (_) {
    const footer = byId("disclaimer-footer");
    if (footer) {
      footer.textContent = FALLBACK_DISCLAIMER;
    }
  }
}

function init() {
  loadBrawlerMetadata();

  const form = byId("lookup-form");
  if (form) {
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const tag = normalizeTag(byId("tag-input").value);
      if (!tag) {
        setStatus("Enter a valid Brawl Stars player tag.", true);
        return;
      }
      analyzeTag(tag);
    });
  }

  const tagInput = byId("tag-input");
  if (tagInput) {
    tagInput.addEventListener("input", () => {
      tagInput.value = tagInput.value.toUpperCase();
    });
  }

  const shareButton = byId("share-button");
  if (shareButton) {
    shareButton.addEventListener("click", copyShareLink);
  }

  document.querySelectorAll(".tab-button").forEach((button) => {
    button.addEventListener("click", () => activateTab(button.dataset.tab));
  });

  document.querySelectorAll("[data-strategy]").forEach((button) => {
    button.addEventListener("click", () => {
      setPlanStrategy(button.dataset.strategy || "resource_efficiency");
    });
  });
  document.querySelectorAll("[data-pool]").forEach((button) => {
    button.addEventListener("click", () => {
      state.mapsPool = button.dataset.pool === "all" ? "all" : "ranked";
      document.querySelectorAll("[data-pool]").forEach((candidate) => {
        const active = candidate.dataset.pool === state.mapsPool;
        candidate.classList.toggle("active", active);
        candidate.setAttribute("aria-pressed", active ? "true" : "false");
      });
      refreshMaps();
    });
  });
  document.querySelectorAll("[data-mode]").forEach((button) => {
    button.addEventListener("click", () => {
      state.mapsMode = button.dataset.mode || "";
      document.querySelectorAll("[data-mode]").forEach((candidate) => {
        const active = (candidate.dataset.mode || "") === state.mapsMode;
        candidate.classList.toggle("active", active);
        candidate.setAttribute("aria-pressed", active ? "true" : "false");
      });
      refreshMaps();
    });
  });
  const activeOnly = byId("active-only");
  if (activeOnly) {
    activeOnly.addEventListener("change", refreshMaps);
  }

  const includeUnrated = byId("include-unrated");
  if (includeUnrated) {
    includeUnrated.addEventListener("change", () => {
      if (state.tag) {
        analyzeTag(state.tag);
      }
    });
  }
  const showAllButton = byId("show-all-button");
  if (showAllButton) {
    showAllButton.addEventListener("click", () => {
      if (includeUnrated) {
        includeUnrated.checked = true;
      }
      if (state.tag) {
        analyzeTag(state.tag);
      }
    });
  }

  const params = new URLSearchParams(window.location.search);
  if (params.get("coins")) {
    byId("coins-input").value = params.get("coins");
  }
  if (params.get("pp")) {
    byId("pp-input").value = params.get("pp");
  }
  if (params.get("pp_weight")) {
    byId("pp-weight").value = params.get("pp_weight");
  }
  if (params.get("include_buffies") === "false") {
    byId("include-buffies").checked = false;
  }
  if (params.get("include_unrated") === "false") {
    byId("include-unrated").checked = false;
  }
  if (params.get("strategy") === "ranked_efficiency") {
    state.planStrategy = "ranked_efficiency";
  }
  syncStrategyButtons();

  const rawTag = params.get("tag");
  if (rawTag !== null) {
    const upper = rawTag.trim().toUpperCase();
    const formatted = upper.startsWith("#") ? upper : `#${upper}`;
    if (tagInput) {
      tagInput.value = formatted;
    }
    const valid = normalizeTag(rawTag);
    if (valid) {
      analyzeTag(valid);
    }
  }

  loadHealth();
  loadActive();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", init);
} else {
  init();
}
