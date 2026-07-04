import 'package:flutter/material.dart';
import 'package:go_router/go_router.dart';

import '../theme/nexus_theme.dart';

/// Bottom navigation shell for Devices / Recent / Settings
class MainShell extends StatelessWidget {
  final Widget child;

  const MainShell({super.key, required this.child});

  int _indexFromLocation(String location) {
    if (location.startsWith('/recent')) return 1;
    if (location.startsWith('/settings')) return 2;
    if (location.startsWith('/trust')) return 3;
    return 0;
  }

  @override
  Widget build(BuildContext context) {
    final location = GoRouterState.of(context).uri.toString();
    final index = _indexFromLocation(location);

    return Scaffold(
      body: child,
      bottomNavigationBar: NavigationBar(
        selectedIndex: index,
        onDestinationSelected: (i) {
          switch (i) {
            case 0:
              context.go('/');
              break;
            case 1:
              context.go('/recent');
              break;
            case 2:
              context.go('/settings');
              break;
            case 3:
              context.go('/trust');
              break;
          }
        },
        destinations: const [
          NavigationDestination(
            icon: Icon(Icons.devices_outlined),
            selectedIcon: Icon(Icons.devices),
            label: 'Devices',
          ),
          NavigationDestination(
            icon: Icon(Icons.history),
            selectedIcon: Icon(Icons.history),
            label: 'Recent',
          ),
          NavigationDestination(
            icon: Icon(Icons.settings_outlined),
            selectedIcon: Icon(Icons.settings),
            label: 'Settings',
          ),
          NavigationDestination(
            icon: Icon(Icons.verified_user_outlined),
            selectedIcon: Icon(Icons.verified_user),
            label: 'Trust',
          ),
        ],
      ),
    );
  }
}

/// Shared app header used on list screens
class NexusAppHeader extends StatelessWidget {
  final VoidCallback? onJoinNetwork;
  final VoidCallback? onNotifications;

  const NexusAppHeader({super.key, this.onJoinNetwork, this.onNotifications});

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
      child: Row(
        children: [
          Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              gradient: NexusTheme.primaryGradient,
              borderRadius: BorderRadius.circular(12),
            ),
            child: const Icon(
              Icons.shield_outlined,
              color: Colors.white,
              size: 22,
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                ShaderMask(
                  shaderCallback: (bounds) =>
                      NexusTheme.titleGradient.createShader(bounds),
                  child: const Text(
                    'Nexus Remote',
                    style: TextStyle(
                      fontSize: 20,
                      fontWeight: FontWeight.bold,
                      color: Colors.white,
                    ),
                  ),
                ),
                Row(
                  children: const [
                    Icon(Icons.lock, size: 12, color: NexusTheme.success),
                    SizedBox(width: 4),
                    Text(
                      'E2EE Secured',
                      style: TextStyle(
                        fontSize: 11,
                        color: NexusTheme.success,
                        fontWeight: FontWeight.w500,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          if (onNotifications != null)
            IconButton(
              icon: const Icon(Icons.notifications_outlined),
              color: NexusTheme.textSecondary,
              onPressed: onNotifications,
            ),
          if (onJoinNetwork != null)
            OutlinedButton.icon(
              onPressed: onJoinNetwork,
              icon: const Icon(Icons.add, size: 18),
              label: const Text('Join Network'),
              style: OutlinedButton.styleFrom(
                foregroundColor: NexusTheme.primary,
                side: const BorderSide(color: NexusTheme.primary),
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 8,
                ),
              ),
            ),
        ],
      ),
    );
  }
}
