import { IconServer2, IconBox, IconApps, IconNetwork, IconHelpHexagon } from '@tabler/icons-react';
import type { Entity } from '../api/types';

export const TYPE_ICON = { equipment: IconServer2, guest: IconBox, service: IconApps, network: IconNetwork, unknown: IconHelpHexagon };
/** An opaque device has the icon of the unknown. */
export const iconOf = (e: Entity) => (e.opaque ? TYPE_ICON.unknown : TYPE_ICON[e.type]);
/** The word for an entity's type; an opaque device is "Unknown". */
export const kindOf = (e: Entity): 'equipment' | 'guest' | 'service' | 'network' | 'unknown' => (e.opaque ? 'unknown' : e.type);
