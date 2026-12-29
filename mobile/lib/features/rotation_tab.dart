import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/api_client.dart';
import '../core/models.dart';
import '../core/providers.dart';
import 'common.dart';

class RotationTab extends ConsumerWidget {
  const RotationTab({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final rotation = ref.watch(rotationProvider);
    return rotation.when(
      loading: () => const Center(child: CircularProgressIndicator()),
      error: (error, stackTrace) => SingleChildScrollView(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            ErrorBanner(message: safeErrorMessage(error)),
            const SizedBox(height: 8),
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton(
                onPressed: () => ref.invalidate(rotationProvider),
                child: const Text('Retry'),
              ),
            ),
          ],
        ),
      ),
      data: (response) => SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(12, 4, 12, 24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              children: <Widget>[
                const Expanded(
                  child: Text(
                    'Live Rotation',
                    style: TextStyle(
                      fontSize: 15,
                      fontWeight: FontWeight.w700,
                      color: kInk,
                    ),
                  ),
                ),
                IconButton(
                  tooltip: 'Refresh rotation',
                  onPressed: () => ref.invalidate(rotationProvider),
                  icon: const Icon(Icons.refresh, color: kMuted),
                ),
              ],
            ),
            if (response.events.isEmpty)
              const Padding(
                padding: EdgeInsets.symmetric(vertical: 16),
                child: Text(
                  'No active events in the current rotation.',
                  style: TextStyle(color: kMuted),
                ),
              )
            else
              ...response.events.map(
                (event) => Padding(
                  padding: const EdgeInsets.only(bottom: 8),
                  child: _EventCard(event: event),
                ),
              ),
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                response.disclaimer,
                style: const TextStyle(
                  color: kMuted,
                  fontSize: 11,
                  height: 1.4,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _EventCard extends StatelessWidget {
  const _EventCard({required this.event});

  final ActiveEvent event;

  @override
  Widget build(BuildContext context) {
    return SurfaceCard(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  event.mapName,
                  style: const TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.w700,
                    color: kInk,
                  ),
                ),
              ),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                decoration: BoxDecoration(
                  color: (event.inMeta ? kOk : kMuted).withValues(alpha: 0.14),
                  borderRadius: BorderRadius.circular(999),
                  border: Border.all(
                    color: (event.inMeta ? kOk : kMuted).withValues(alpha: 0.4),
                    width: 1,
                  ),
                ),
                child: Text(
                  event.inMeta ? 'In meta' : 'Not in meta',
                  style: TextStyle(
                    color: event.inMeta ? kOk : kMuted,
                    fontSize: 11,
                    fontWeight: FontWeight.w800,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 2),
          Text(
            event.mode,
            style: const TextStyle(
              color: kCyan,
              fontSize: 12,
              fontWeight: FontWeight.w700,
            ),
          ),
          const SizedBox(height: 6),
          if (event.windows.isEmpty)
            const Text(
              'No time windows reported.',
              style: TextStyle(color: kMuted, fontSize: 11),
            )
          else
            ...event.windows.map(
              (window) => Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Text(
                  '${window.startTime} → ${window.endTime}',
                  style: const TextStyle(color: kMuted, fontSize: 11),
                ),
              ),
            ),
        ],
      ),
    );
  }
}
