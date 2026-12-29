import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/api_client.dart';
import 'analysis_state.dart';
import 'common.dart';

class AnalysisForm extends ConsumerStatefulWidget {
  const AnalysisForm({super.key});

  @override
  ConsumerState<AnalysisForm> createState() => _AnalysisFormState();
}

class _AnalysisFormState extends ConsumerState<AnalysisForm> {
  final TextEditingController _tagController = TextEditingController();
  final TextEditingController _coinsController = TextEditingController();
  final TextEditingController _ppController = TextEditingController();
  final TextEditingController _ppWeightController = TextEditingController(
    text: '2.0',
  );
  bool _includeBuffies = true;
  bool _includeUnrated = true;
  String? _formError;

  @override
  void dispose() {
    _tagController.dispose();
    _coinsController.dispose();
    _ppController.dispose();
    _ppWeightController.dispose();
    super.dispose();
  }

  int? _parseOptionalUint(String raw, String label) {
    final text = raw.trim();
    if (text.isEmpty) return null;
    final value = int.tryParse(text);
    if (value == null || value < 0 || value > 4294967295) {
      throw FormatException('Enter a non-negative whole number for $label.');
    }
    return value;
  }

  double _parsePpWeight(String raw) {
    final value = double.tryParse(raw.trim());
    if (value == null || !value.isFinite || value < 0) {
      throw const FormatException('PP weight must be a non-negative number.');
    }
    return value;
  }

  void _analyze() {
    FocusScope.of(context).unfocus();
    setState(() => _formError = null);
    try {
      final tag = normalizePlayerTag(_tagController.text);
      final coins = _parseOptionalUint(_coinsController.text, 'Coins');
      final pp = _parseOptionalUint(_ppController.text, 'Power Pts');
      final ppWeight = _parsePpWeight(_ppWeightController.text);
      unawaited(
        ref
            .read(analysisProvider.notifier)
            .analyze(
              PlanRequest(
                tag: tag,
                coins: coins,
                pp: pp,
                ppWeight: ppWeight,
                includeBuffies: _includeBuffies,
                includeUnrated: _includeUnrated,
              ),
            ),
      );
    } on FormatException catch (error) {
      setState(() => _formError = error.message.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final analysis = ref.watch(analysisProvider);
    final error = _formError ?? analysis.errorMessage;
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
      child: SurfaceCard(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              children: <Widget>[
                Expanded(
                  child: TextField(
                    key: const Key('player_tag_field'),
                    controller: _tagController,
                    textInputAction: TextInputAction.done,
                    onSubmitted: (_) => _analyze(),
                    decoration: const InputDecoration(
                      labelText: 'Player Tag',
                      hintText: '#YOURTAG',
                    ),
                  ),
                ),
                const SizedBox(width: 10),
                FilledButton(
                  key: const Key('analyze_button'),
                  onPressed: analysis.isLoading ? null : _analyze,
                  child: analysis.isLoading
                      ? const Row(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            SizedBox(
                              width: 14,
                              height: 14,
                              child: CircularProgressIndicator(
                                strokeWidth: 2,
                                color: kAccentInk,
                              ),
                            ),
                            SizedBox(width: 8),
                            Text('Analyzing…'),
                          ],
                        )
                      : const Text('Analyze Account'),
                ),
              ],
            ),
            const SizedBox(height: 10),
            Wrap(
              spacing: 10,
              runSpacing: 8,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: <Widget>[
                SizedBox(
                  width: 112,
                  child: TextField(
                    key: const Key('coins_field'),
                    controller: _coinsController,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(
                      labelText: 'Coins',
                      hintText: 'optional',
                    ),
                  ),
                ),
                SizedBox(
                  width: 132,
                  child: TextField(
                    key: const Key('pp_field'),
                    controller: _ppController,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(
                      labelText: 'Power Pts',
                      hintText: 'optional',
                    ),
                  ),
                ),
                SizedBox(
                  width: 112,
                  child: TextField(
                    key: const Key('pp_weight_field'),
                    controller: _ppWeightController,
                    keyboardType: const TextInputType.numberWithOptions(
                      decimal: true,
                    ),
                    decoration: const InputDecoration(labelText: 'PP Weight'),
                  ),
                ),
                _LabeledSwitch(
                  label: 'Include Buffies',
                  value: _includeBuffies,
                  onChanged: (value) => setState(() => _includeBuffies = value),
                ),
                _LabeledSwitch(
                  label: 'Include Unrated',
                  value: _includeUnrated,
                  onChanged: (value) => setState(() => _includeUnrated = value),
                ),
              ],
            ),
            if (analysis.isLoading) ...<Widget>[
              const SizedBox(height: 8),
              const LinearProgressIndicator(minHeight: 3),
            ],
            if (error != null) ...<Widget>[
              const SizedBox(height: 8),
              ErrorBanner(key: const Key('analysis_error'), message: error),
            ],
          ],
        ),
      ),
    );
  }
}

class _LabeledSwitch extends StatelessWidget {
  const _LabeledSwitch({
    required this.label,
    required this.value,
    required this.onChanged,
  });

  final String label;
  final bool value;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Switch(value: value, onChanged: onChanged),
        Text(label, style: const TextStyle(color: kMuted, fontSize: 12)),
      ],
    );
  }
}
