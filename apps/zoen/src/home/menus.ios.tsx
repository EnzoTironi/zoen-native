import { Host } from '@expo/ui';
import { Button, Menu } from '@expo/ui/swift-ui';
import { buttonStyle, frame, labelStyle } from '@expo/ui/swift-ui/modifiers';
import { router } from 'expo-router';
import { t } from '../i18n/index.ts';
import { useTheme } from '../theme';
import { homeCardActions, type HomeCardActionId } from './card-actions';
import type { HomeActionsProps, HomeCardMenuProps } from './menus.types';

export function HomeActions({
  canOrganize = false,
  hiddenCount = 0,
  onRestoreHidden,
}: HomeActionsProps) {
  const { scheme, colors } = useTheme();
  return (
    <Host testID="home-actions-host" matchContents colorScheme={scheme} seedColor={colors.accent}>
      <Menu
        label={t('home.add')}
        systemImage="plus"
        modifiers={[
          buttonStyle('glass'),
          labelStyle('iconOnly'),
          frame({ minWidth: 44, minHeight: 44 }),
        ]}
      >
        {canOrganize ? (
          <Button
            label={t('home.organize')}
            systemImage="arrow.up.arrow.down"
            onPress={() => router.push('/home-order')}
          />
        ) : null}
        {hiddenCount > 0 && onRestoreHidden ? (
          <Button
            testID="home-restore-hidden-apps"
            label={t('home.restoreHiddenCount', { count: hiddenCount })}
            systemImage="arrow.uturn.backward"
            onPress={onRestoreHidden}
          />
        ) : null}
        <Button
          label={t('home.addMiniapp')}
          systemImage="square.grid.2x2"
          onPress={() => router.push('/miniapps')}
        />
        <Button
          label={t('home.newChat')}
          systemImage="square.and.pencil"
          onPress={() => router.push('/new-chat')}
        />
        <Button
          label={t('home.activity')}
          systemImage="square.stack"
          onPress={() => router.push('/activity')}
        />
        <Button
          label={t('home.search')}
          systemImage="magnifyingglass"
          onPress={() => router.push('/search')}
        />
      </Menu>
    </Host>
  );
}

export function HomeCardMenu(props: HomeCardMenuProps) {
  const { name, testID, pinned, conversationPinned } = props;
  const { scheme } = useTheme();
  const symbols = {
    'home-pin': pinned ? 'pin.slash' : 'pin',
    'conversation-pin': conversationPinned ? 'pin.slash' : 'pin',
    'conversation-organize': 'arrow.up.arrow.down',
    'move-earlier': 'arrow.up',
    'move-later': 'arrow.down',
    history: 'clock.arrow.circlepath',
    details: 'info.circle',
  } as const satisfies Record<HomeCardActionId, string>;
  return (
    <Host testID={testID ? `${testID}-host` : undefined} matchContents colorScheme={scheme}>
      <Menu
        label={t('home.options', { name })}
        systemImage="ellipsis"
        modifiers={[
          buttonStyle('glass'),
          labelStyle('iconOnly'),
          frame({ minWidth: 44, minHeight: 44 }),
        ]}
      >
        {homeCardActions(props).map(({ id, label, onPress }) => (
          <Button key={id} label={label} systemImage={symbols[id]} onPress={onPress} />
        ))}
      </Menu>
    </Host>
  );
}
