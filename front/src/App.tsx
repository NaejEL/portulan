import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { AppShell, Burger, Tooltip, UnstyledButton, ActionIcon, ScrollArea, Button } from '@mantine/core';
import { useDisclosure, useMediaQuery, useLocalStorage } from '@mantine/hooks';
import {
  IconLayoutDashboard, IconServer2, IconTopologyStar3, IconVersions, IconPlug, IconSettings,
  IconLayoutSidebarLeftCollapse, IconLayoutSidebarLeftExpand, IconLogout,
} from '@tabler/icons-react';
import { Ctx, type Detail } from './app/context';
import { useRoute, type PageId } from './app/router';
import { useIndex } from './app/model';
import { EMPTY_DATA, store, useNow, useStore } from './api/store';
import { isCounted } from './api/state';
import { ago } from './api/format';
import { PALETTES, PALETTE_KEY, storedPalette } from './app/palettes';
import { DetailModal } from './modals/DetailModal';
import { HomePage } from './pages/Home';
import { InventoryPage } from './pages/Inventory';
import { TopologyPage } from './pages/Topology';
import { VersionsPage } from './pages/Versions';
import { SourcesPage } from './pages/Sources';
import { SettingsPage } from './pages/Settings';
import { FirstRunPage, SignInPage } from './pages/Auth';
import { PaletteMenu, SchemeSwitch } from './ui/ThemeControls';
import { Mark } from './ui/Mark';

const NAV: { id: PageId; label: string; icon: typeof IconServer2 }[] = [
  { id: 'home', label: 'Home', icon: IconLayoutDashboard },
  { id: 'inventory', label: 'Inventory', icon: IconServer2 },
  { id: 'topology', label: 'Topology', icon: IconTopologyStar3 },
  { id: 'versions', label: 'Versions & drift', icon: IconVersions },
];
const NAV_BOTTOM: typeof NAV = [
  { id: 'sources', label: 'Sources', icon: IconPlug },
  { id: 'settings', label: 'Settings', icon: IconSettings },
];
const PAGE_NAME: Record<PageId, string> = { home: 'Home', inventory: 'Inventory', topology: 'Topology', versions: 'Versions & drift', sources: 'Sources', settings: 'Settings' };

function NavItem({ id, label, icon: I, active, rail, badge, onClick }: {
  id: PageId; label: string; icon: typeof IconServer2; active: boolean; rail: boolean; badge?: ReactNode; onClick: () => void;
}) {
  const btn = (
    <UnstyledButton component="a" href={`#/${id}`} className={`nav-item ${active ? 'active' : ''}`}
      aria-current={active ? 'page' : undefined} aria-label={rail ? label : undefined} onClick={onClick}>
      <I size={19} stroke={1.7} />
      {!rail && <span className="nav-label">{label}</span>}
      {badge}
    </UnstyledButton>
  );
  return rail ? <Tooltip label={label} position="right">{btn}</Tooltip> : btn;
}

/** The live chip of the top bar: how many sources answer, and the age of the last message from the server. */
function LiveChip({ isPhone }: { isPhone: boolean }) {
  const s = useStore();
  const now = useNow();
  const data = s.data ?? EMPTY_DATA;
  const loading = s.status === 'loading';
  const answering = data.sources.filter((x) => x.state !== 'unreachable').length; // a stale source still answers
  const age = s.lastEventAt ? ago(new Date(s.lastEventAt).toISOString(), now) : 'not yet';
  const mode = loading ? 'connecting' : s.live;
  const text = mode === 'connecting' ? 'Connecting…'
    : mode === 'reconnecting' ? `Reconnecting… values are from ${age}`
      : `Live · ${answering} of ${data.sources.length} sources answer · ${age}`;
  return (
    <span className={`livechip ${mode}`} role="status" data-live={mode}>
      <i aria-hidden />
      {isPhone ? <span className="sr-only">{text}</span> : text}
    </span>
  );
}

function Shell({ palette, setPalette }: { palette: string; setPalette: (p: string) => void }) {
  const snap = useStore();
  const [route, go] = useRoute();
  const data = snap.data ?? EMPTY_DATA;
  const ix = useIndex(snap.data);
  const loading = snap.status === 'loading';
  const isPhone = !!useMediaQuery('(max-width: 47.99em)', false, { getInitialValueInEffect: false });
  const [drawer, { toggle: toggleDrawer, close: closeDrawer }] = useDisclosure(false);
  const [rail, setRail] = useLocalStorage({ key: 'portulan-rail', defaultValue: false });
  const [detail, setDetail] = useState<Detail | null>(null);

  useEffect(() => { closeDrawer(); window.scrollTo(0, 0); }, [route.page, closeDrawer]);
  useEffect(() => { document.title = `${PAGE_NAME[route.page]} · Portulan`; }, [route.page]);

  const counts = useMemo(() => ({
    home: data.attention.filter((a) => isCounted(a.state)).length,
    versions: data.attention.filter((a) => (a.kind === 'freshness' || a.kind === 'drift') && isCounted(a.state)).length,
    sources: data.sources.filter((s) => s.state === 'unreachable' || s.state === 'stale').length,
  }), [data.attention, data.sources]);
  const alertCount = data.attention.filter((a) => a.state === 'alert' || a.state === 'unreachable').length;
  const badge = (n: number, tone: 'alert' | 'warn', what: string) => (loading || !n ? undefined
    : <span className="nav-badge" data-tone={tone} data-badge={what} aria-label={`${n} need attention`}>{n}</span>);

  const ctx = { data, ix, loading, open: setDetail, go, isPhone, palette, setPalette };
  const showRail = rail && !isPhone;
  const fullBleed = route.page === 'topology';

  const renderNav = (items: typeof NAV) => items.map((n) => (
    <NavItem key={n.id} {...n} rail={showRail} active={route.page === n.id} onClick={closeDrawer}
      badge={n.id === 'home' ? badge(counts.home, alertCount ? 'alert' : 'warn', 'home')
        : n.id === 'versions' ? badge(counts.versions, 'warn', 'versions')
          : n.id === 'sources' ? badge(counts.sources, 'alert', 'sources') : undefined} />
  ));

  return (
    <Ctx.Provider value={ctx}>
      <a className="skip" href="#main">Skip to content</a>
      <AppShell header={{ height: 56 }} navbar={{ width: showRail ? 64 : 232, breakpoint: 'sm', collapsed: { mobile: !drawer } }} padding={0}>
        <AppShell.Header className="topbar">
          <div className="topbar-left">
            <Burger opened={drawer} onClick={toggleDrawer} hiddenFrom="sm" size="sm" aria-label={drawer ? 'Close navigation' : 'Open navigation'} />
            <Tooltip label={rail ? 'Expand the sidebar' : 'Collapse the sidebar'}>
              <ActionIcon variant="subtle" visibleFrom="sm" onClick={() => setRail(!rail)} aria-label={rail ? 'Expand the sidebar' : 'Collapse the sidebar'} className="hdr-icon">
                {rail ? <IconLayoutSidebarLeftExpand size={19} stroke={1.7} /> : <IconLayoutSidebarLeftCollapse size={19} stroke={1.7} />}
              </ActionIcon>
            </Tooltip>
            <a className="brand" href="#/home"><Mark /><span>Portulan</span></a>
            <LiveChip isPhone={isPhone} />
          </div>
          <div className="topbar-right">
            <PaletteMenu palette={palette} setPalette={setPalette} compact={isPhone} />
            <SchemeSwitch />
            <Tooltip label={`Sign out${snap.username ? ` (${snap.username})` : ''}`}>
              <ActionIcon variant="subtle" className="hdr-icon" aria-label="Sign out" onClick={() => void store.signOut().catch(() => undefined)}>
                <IconLogout size={19} stroke={1.7} />
              </ActionIcon>
            </Tooltip>
          </div>
        </AppShell.Header>

        <AppShell.Navbar className={`sidenav ${showRail ? 'is-rail' : ''}`} aria-label="Main navigation">
          <AppShell.Section grow component={ScrollArea} className="nav-sec" data-nav-group="main">
            {!showRail && <div className="nav-caption">Observe · know · act</div>}
            {renderNav(NAV)}
          </AppShell.Section>
          <AppShell.Section className="nav-sec nav-bottom" data-nav-group="bottom">{renderNav(NAV_BOTTOM)}</AppShell.Section>
        </AppShell.Navbar>

        <AppShell.Main id="main" className={fullBleed ? 'main main-bleed' : 'main'}>
          <div className={fullBleed ? 'page page-bleed' : 'page'} key={route.page}>
            {snap.status === 'error' ? (
              <section className="card"><div className="card-body">
                <h1 className="page-title">The data could not be loaded</h1>
                <p className="page-sub">{snap.error}</p>
                <Button mt="md" variant="default" onClick={() => store.retry()}>Retry</Button>
              </div></section>
            ) : <>
              {route.page === 'home' && <HomePage />}
              {route.page === 'inventory' && <InventoryPage focus={route.params.get('focus')} hostParam={route.params.get('host')} typeParam={route.params.get('type')} />}
              {route.page === 'topology' && <TopologyPage />}
              {route.page === 'versions' && <VersionsPage tab={route.params.get('tab')} />}
              {route.page === 'sources' && <SourcesPage />}
              {route.page === 'settings' && <SettingsPage />}
            </>}
          </div>
        </AppShell.Main>
      </AppShell>
      <DetailModal detail={detail} onClose={() => setDetail(null)} />
    </Ctx.Provider>
  );
}

export function App() {
  const snap = useStore();
  const [palette, setPaletteState] = useState(storedPalette);
  const setPalette = (p: string) => {
    if (!PALETTES.some((x) => x.id === p)) return;
    setPaletteState(p);
    try { localStorage.setItem(PALETTE_KEY, p); } catch { /* storage may be unavailable */ }
  };
  useEffect(() => { document.documentElement.dataset.palette = palette; }, [palette]);
  useEffect(() => { void store.boot(); }, []);

  // A signed-out user keeps no data on screen: the shell is not mounted at all.
  if (snap.auth === 'booting') return <div className="boot" role="status" aria-busy="true"><span className="sr-only">Loading</span></div>;
  if (snap.auth === 'setup') return <FirstRunPage transport={snap.transport} palette={palette} setPalette={setPalette} />;
  if (snap.auth === 'signed_out') return <SignInPage transport={snap.transport} palette={palette} setPalette={setPalette} startError={snap.error} />;
  return <Shell palette={palette} setPalette={setPalette} />;
}
