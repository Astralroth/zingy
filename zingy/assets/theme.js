// Runs before the page is drawn, so that it doesn't start with the other theme.
try {
  const theme = localStorage.getItem("zingy-theme");
  if (theme) document.documentElement.dataset.theme = theme;
} catch {}
