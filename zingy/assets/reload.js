// Only with `cargo dev`: reloads the page when the application starts again.
(() => {
  let started;
  const check = async () => {
    try {
      const now = await (await fetch("/_zingy/started")).text();
      if (started && now !== started) return location.reload();
      started = now;
    } catch {
      // It is restarting.
    }
    setTimeout(check, 500);
  };
  check();
})();
