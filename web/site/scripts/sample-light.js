(() => {
  const light = new URLSearchParams(location.search).get('light');
  if (light !== 'Sunset' && light !== 'Moonrise') return;
  const landscape = document.getElementById('landscape');
  const mounted = new MutationObserver(() => {
    const select = landscape.querySelector('select[data-ui="light"]');
    if (!select?.options.length) return;
    mounted.disconnect();
    select.value = light;
    select.dispatchEvent(new Event('change'));
  });
  mounted.observe(landscape, { childList: true, subtree: true });
})();
