import 'package:material_ui/material_ui.dart';

import 'features/analysis_form.dart';
import 'features/common.dart';
import 'features/maps_tab.dart';
import 'features/rotation_tab.dart';
import 'features/settings_tab.dart';
import 'features/upgrade_order_tab.dart';

ThemeData buildDarkTheme() {
  const scheme = ColorScheme.dark(
    primary: kAccent,
    onPrimary: kAccentInk,
    secondary: kCyan,
    onSecondary: kAccentInk,
    tertiary: kGold,
    onTertiary: Color(0xFF1A1300),
    surface: kSurface,
    onSurface: kInk,
    error: kDanger,
    onError: kAccentInk,
    outline: kBorder,
  );
  const inputRadius = BorderRadius.all(Radius.circular(10));
  return ThemeData(
    useMaterial3: true,
    brightness: Brightness.dark,
    colorScheme: scheme,
    scaffoldBackgroundColor: kBg,
    appBarTheme: const AppBarTheme(
      backgroundColor: kBg,
      foregroundColor: kInk,
      elevation: 0,
      scrolledUnderElevation: 0,
      surfaceTintColor: Colors.transparent,
      centerTitle: false,
      titleTextStyle: TextStyle(
        color: kInk,
        fontSize: 20,
        fontWeight: FontWeight.w800,
        letterSpacing: -0.3,
      ),
    ),
    cardTheme: CardThemeData(
      color: kSurface,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: const BorderSide(color: kBorder, width: 1),
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: kSurfaceDeep,
      isDense: true,
      labelStyle: const TextStyle(color: kMuted),
      floatingLabelStyle: const TextStyle(color: kGold),
      hintStyle: TextStyle(color: kMuted.withValues(alpha: 0.72)),
      enabledBorder: const OutlineInputBorder(
        borderRadius: inputRadius,
        borderSide: BorderSide(color: kBorder, width: 1),
      ),
      focusedBorder: const OutlineInputBorder(
        borderRadius: inputRadius,
        borderSide: BorderSide(color: kGold, width: 1.5),
      ),
      errorBorder: const OutlineInputBorder(
        borderRadius: inputRadius,
        borderSide: BorderSide(color: kDanger, width: 1),
      ),
      focusedErrorBorder: const OutlineInputBorder(
        borderRadius: inputRadius,
        borderSide: BorderSide(color: kDanger, width: 1.5),
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: kAccent,
        foregroundColor: kAccentInk,
        disabledBackgroundColor: kSurfaceRaised,
        disabledForegroundColor: kMuted,
        elevation: 0,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 14),
        textStyle: const TextStyle(fontWeight: FontWeight.w800, fontSize: 13),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(foregroundColor: kCyan),
    ),
    iconButtonTheme: IconButtonThemeData(
      style: IconButton.styleFrom(foregroundColor: kMuted),
    ),
    progressIndicatorTheme: const ProgressIndicatorThemeData(
      color: kAccent,
      linearTrackColor: kSurfaceDeep,
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith((states) {
        return states.contains(WidgetState.selected) ? Colors.white : kMuted;
      }),
      trackColor: WidgetStateProperty.resolveWith((states) {
        return states.contains(WidgetState.selected) ? kAccent : kSurfaceRaised;
      }),
      trackOutlineColor: WidgetStateProperty.all(kBorder),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: kGold,
      selectionColor: kAccent.withValues(alpha: 0.35),
      selectionHandleColor: kCyan,
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: kSurface,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      indicatorColor: kCyan.withValues(alpha: 0.16),
      iconTheme: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return IconThemeData(color: selected ? kCyan : kMuted, size: 24);
      }),
      labelTextStyle: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return TextStyle(
          fontSize: 11,
          fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
          color: selected ? kInk : kMuted,
        );
      }),
    ),
    dividerColor: kBorder,
  ).copyWith(
    textTheme: ThemeData.dark(useMaterial3: true).textTheme
        .apply(bodyColor: kInk, displayColor: kInk),
  );
}

class BsApp extends StatelessWidget {
  const BsApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Brawl Planner',
      debugShowCheckedModeBanner: false,
      theme: buildDarkTheme(),
      home: const HomeShell(),
    );
  }
}

class HomeShell extends StatefulWidget {
  const HomeShell({super.key});

  @override
  State<HomeShell> createState() => _HomeShellState();
}

class _HomeShellState extends State<HomeShell> {
  int _selectedIndex = 0;

  Widget _currentTab() {
    switch (_selectedIndex) {
      case 0:
        return const UpgradeOrderTab();
      case 1:
        return const MapsTab();
      case 2:
        return const RotationTab();
      default:
        return const SettingsTab();
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text(
          'Brawl Planner',
          style: TextStyle(fontWeight: FontWeight.w800),
        ),
      ),
      body: SafeArea(
        child: Column(
          children: <Widget>[
            const AnalysisForm(),
            Expanded(child: _currentTab()),
          ],
        ),
      ),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _selectedIndex,
        onDestinationSelected: (index) =>
            setState(() => _selectedIndex = index),
        destinations: const <NavigationDestination>[
          NavigationDestination(
            icon: Icon(Icons.leaderboard_outlined),
            selectedIcon: Icon(Icons.leaderboard),
            label: 'Upgrade Order',
          ),
          NavigationDestination(
            icon: Icon(Icons.map_outlined),
            selectedIcon: Icon(Icons.map),
            label: 'Maps',
          ),
          NavigationDestination(
            icon: Icon(Icons.event_outlined),
            selectedIcon: Icon(Icons.event),
            label: 'Rotation',
          ),
          NavigationDestination(
            icon: Icon(Icons.settings_outlined),
            selectedIcon: Icon(Icons.settings),
            label: 'Settings',
          ),
        ],
      ),
    );
  }
}
