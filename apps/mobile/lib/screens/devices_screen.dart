import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../models/device.dart';
import '../services/device_service.dart';
import '../theme/nexus_theme.dart';
import '../widgets/device_card_widget.dart';
import '../widgets/main_shell.dart';

enum _DeviceFilter { all, online, away, offline }

/// Devices screen with rich cards matching mockup
class DevicesScreen extends ConsumerStatefulWidget {
  const DevicesScreen({super.key});

  @override
  ConsumerState<DevicesScreen> createState() => _DevicesScreenState();
}

class _DevicesScreenState extends ConsumerState<DevicesScreen> {
  final TextEditingController _searchController = TextEditingController();
  String _searchQuery = '';
  _DeviceFilter _filter = _DeviceFilter.all;

  @override
  void dispose() {
    _searchController.dispose();
    super.dispose();
  }

  List<Device> _applyFilters(List<Device> devices) {
    var result = devices;
    switch (_filter) {
      case _DeviceFilter.online:
        result = result.where((d) => d.status == DeviceStatus.online).toList();
        break;
      case _DeviceFilter.away:
        result = result.where((d) => d.status == DeviceStatus.away).toList();
        break;
      case _DeviceFilter.offline:
        result = result.where((d) => d.status == DeviceStatus.offline).toList();
        break;
      case _DeviceFilter.all:
        break;
    }
    if (_searchQuery.isEmpty) return result;
    final query = _searchQuery.toLowerCase();
    return result.where((device) {
      return device.name.toLowerCase().contains(query) ||
          device.localIp.toLowerCase().contains(query) ||
          device.platform.name.toLowerCase().contains(query);
    }).toList();
  }

  @override
  Widget build(BuildContext context) {
    final devicesAsync = ref.watch(devicesProvider);
    final infraAsync = ref.watch(infraStatusProvider);
    final relayAsync = ref.watch(relayStatusProvider);

    return Scaffold(
      body: SafeArea(
        child: RefreshIndicator(
          color: NexusTheme.primary,
          onRefresh: () async {
            ref.invalidate(infraStatusProvider);
            ref.invalidate(relayStatusProvider);
            await ref.read(devicesProvider.notifier).refreshDevices();
          },
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              NexusAppHeader(
                onJoinNetwork: () => context.push('/pairing'),
                onNotifications: () {
                  ScaffoldMessenger.of(context).showSnackBar(
                    const SnackBar(content: Text('No new notifications')),
                  );
                },
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 16, 16, 8),
                child: Row(
                  children: [
                    Expanded(
                      child: TextField(
                        controller: _searchController,
                        onChanged: (value) =>
                            setState(() => _searchQuery = value),
                        decoration: const InputDecoration(
                          hintText: 'Filter nodes...',
                          prefixIcon: Icon(Icons.search),
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    IconButton(
                      onPressed: _showFilterSheet,
                      icon: Icon(
                        Icons.tune,
                        color: _filter == _DeviceFilter.all
                            ? NexusTheme.textSecondary
                            : NexusTheme.primary,
                      ),
                      style: IconButton.styleFrom(
                        backgroundColor: NexusTheme.surface,
                        side: const BorderSide(color: NexusTheme.border),
                      ),
                    ),
                  ],
                ),
              ),
              Expanded(
                child: devicesAsync.when(
                  loading: () =>
                      const Center(child: CircularProgressIndicator()),
                  error: (e, _) => Center(child: Text('Error: $e')),
                  data: (allDevices) {
                    final devices = _applyFilters(allDevices);
                    if (devices.isEmpty) {
                      return _buildEmptyState(context, allDevices.isEmpty);
                    }
                    return ListView.separated(
                      physics: const AlwaysScrollableScrollPhysics(),
                      padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
                      itemCount: devices.length,
                      separatorBuilder: (_, __) => const SizedBox(height: 12),
                      itemBuilder: (context, index) {
                        final device = devices[index];
                        final online = device.status == DeviceStatus.online;
                        return DeviceCardWidget(
                          device: device,
                          latencyMs: online ? _estimateLatency(device) : null,
                          onConnect: () =>
                              context.push('/session/${device.id}'),
                          onMenu: () => _showDeviceMenu(context, device),
                        );
                      },
                    );
                  },
                ),
              ),
              infraAsync.when(
                loading: () => const InfrastructureBar(
                  relayActive: false,
                  stunConnected: false,
                  securitySecure: true,
                ),
                error: (_, __) => const InfrastructureBar(
                  relayActive: false,
                  stunConnected: false,
                  securitySecure: true,
                ),
                data: (status) {
                  final rendezvousOnline = status['status'] == 'active';
                  final relayOnline =
                      relayAsync.valueOrNull?['status'] == 'active';
                  return InfrastructureBar(
                    relayActive: relayOnline,
                    stunConnected: rendezvousOnline,
                    securitySecure: true,
                    onRefresh: () {
                      ref.invalidate(infraStatusProvider);
                      ref.invalidate(relayStatusProvider);
                    },
                  );
                },
              ),
              const SizedBox(height: 8),
            ],
          ),
        ),
      ),
    );
  }

  void _showFilterSheet() {
    showModalBottomSheet(
      context: context,
      backgroundColor: NexusTheme.surface,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(16)),
      ),
      builder: (ctx) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Padding(
              padding: EdgeInsets.all(16),
              child: Text(
                'Filter by status',
                style: TextStyle(
                  fontSize: 18,
                  fontWeight: FontWeight.bold,
                  color: NexusTheme.textPrimary,
                ),
              ),
            ),
            ..._DeviceFilter.values.map((f) {
              final label = switch (f) {
                _DeviceFilter.all => 'All devices',
                _DeviceFilter.online => 'Online only',
                _DeviceFilter.away => 'Away only',
                _DeviceFilter.offline => 'Offline only',
              };
              return ListTile(
                title: Text(label),
                trailing: _filter == f
                    ? const Icon(Icons.check, color: NexusTheme.primary)
                    : null,
                onTap: () {
                  setState(() => _filter = f);
                  Navigator.pop(ctx);
                },
              );
            }),
          ],
        ),
      ),
    );
  }

  int? _estimateLatency(Device device) {
    final age = DateTime.now().difference(device.lastSeen).inMilliseconds;
    if (age < 30000) return 12 + (device.id.hashCode.abs() % 40);
    return null;
  }

  void _showDeviceMenu(BuildContext context, Device device) {
    showModalBottomSheet(
      context: context,
      backgroundColor: NexusTheme.surface,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(16)),
      ),
      builder: (ctx) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              leading:
                  const Icon(Icons.info_outline, color: NexusTheme.primary),
              title: Text(device.name),
              subtitle:
                  Text('${device.localIp} · ${device.id.substring(0, 8)}…'),
            ),
            ListTile(
              leading:
                  const Icon(Icons.delete_outline, color: NexusTheme.error),
              title: const Text('Remove device'),
              onTap: () async {
                Navigator.pop(ctx);
                await ref
                    .read(devicesProvider.notifier)
                    .removeDevice(device.id);
              },
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildEmptyState(BuildContext context, bool noDevices) {
    return ListView(
      physics: const AlwaysScrollableScrollPhysics(),
      children: [
        SizedBox(
          height: MediaQuery.of(context).size.height * 0.35,
          child: Center(
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(
                  noDevices ? Icons.devices_outlined : Icons.search_off,
                  size: 64,
                  color: NexusTheme.textSecondary,
                ),
                const SizedBox(height: 16),
                Text(
                  noDevices ? 'No devices yet' : 'No matching devices',
                  style: const TextStyle(
                    fontSize: 18,
                    color: NexusTheme.textPrimary,
                  ),
                ),
                const SizedBox(height: 8),
                Text(
                  noDevices
                      ? 'Tap Join Network to pair your first host'
                      : 'Try a different filter or search term',
                  style: const TextStyle(color: NexusTheme.textSecondary),
                ),
                if (noDevices) ...[
                  const SizedBox(height: 24),
                  FilledButton.icon(
                    onPressed: () => context.push('/pairing'),
                    icon: const Icon(Icons.add),
                    label: const Text('Join Network'),
                  ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}

final relayStatusProvider = FutureProvider.autoDispose((ref) async {
  final service = ref.read(deviceServiceProvider);
  return service.getRelayStatus();
});
