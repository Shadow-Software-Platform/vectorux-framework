using UnrealBuildTool;

public class VuxEditor : ModuleRules
{
	public VuxEditor(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;

		PublicDependencyModuleNames.AddRange(new string[]
		{
			"Core",
			"CoreUObject",
			"Engine",
			"InputCore",
			"Slate",
			"SlateCore",
			"Json",
			"JsonUtilities",
			"ProceduralMeshComponent",
			"RenderCore",
			"RHI",
			"ImageWrapper",
			"ApplicationCore"
		});

		PrivateDependencyModuleNames.AddRange(new string[]
		{
		});
	}
}
