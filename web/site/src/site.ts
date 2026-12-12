const menu = document.querySelector<HTMLDetailsElement>('.mobile-nav')!;
document.addEventListener('click', (event) => {
  const target = event.target;
  if (menu.open && target instanceof Element && (!menu.contains(target) || target.closest('a'))) {
    menu.open = false;
  }
});
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && menu.open) {
    menu.open = false;
    menu.querySelector('summary')!.focus();
  }
});

// Keep just one picture in the document until another sky is requested.
// Replace it only after the correct crop for this viewport has decoded.
const hero = document.querySelector<HTMLElement>('.hero')!;
const lighting = hero.querySelector<HTMLElement>('.lighting')!;
const skies = lighting.querySelectorAll('button');
let pending = 0;
lighting.hidden = false;
skies.forEach((button) => {
  button.addEventListener('click', async () => {
    const request = ++pending;
    const sky = button.dataset.sky!;
    if (sky === hero.dataset.light) return;
    const current = hero.querySelector('picture')!;
    const next = current.cloneNode(true) as HTMLPictureElement;
    const image = next.querySelector('img')!;
    next.querySelector('source')!.srcset = './art/' + sky + '-tall.webp';
    image.src = './art/' + sky + '-wide.webp';
    try {
      await image.decode();
    } catch {
      // If the browser switched sources on rotation, use the selected crop.
      if (!image.naturalWidth) return;
    }
    if (request !== pending) return;

    current.before(next);
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
      current.remove();
    } else {
      const fade = current.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 480, easing: 'ease-out' });
      fade.onfinish = () => current.remove();
    }
    hero.dataset.light = sky;
    document.querySelectorAll<HTMLAnchorElement>('a[data-demo]').forEach((link) => {
      const url = new URL(link.href);
      url.searchParams.set('light', button.title);
      link.href = url.href;
    });
    skies.forEach((option) => option.setAttribute('aria-pressed', String(option === button)));
    lighting.querySelector('span')!.textContent = button.title;
  });
});

// A normal link still opens the standalone, offline Garden without a dialog.
const demo = document.querySelector<HTMLDialogElement>('#demo')!;
document.querySelectorAll<HTMLAnchorElement>('a[data-demo]').forEach((link) => {
  link.addEventListener('click', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || event.button || !demo.showModal) return;
    event.preventDefault();
    const frame = document.createElement('iframe');
    const status = demo.querySelector('p')!;
    status.hidden = false;
    frame.title = 'Sample Garden with fictional memories';
    frame.sandbox.add('allow-scripts');
    frame.addEventListener('load', () => {
      if (frame.isConnected) status.hidden = true;
    }, { once: true });
    frame.src = link.href;
    demo.append(frame);
    demo.showModal();
  });
});
demo.addEventListener('close', () => demo.querySelector('iframe')?.remove());
