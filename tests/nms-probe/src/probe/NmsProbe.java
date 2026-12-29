package probe;

import java.lang.reflect.Field;
import net.minecraft.core.BlockPosition;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.WorldServer;
import net.minecraft.world.level.block.state.IBlockData;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.craftbukkit.v1_20_R3.CraftServer;
import org.bukkit.craftbukkit.v1_20_R3.CraftWorld;
import org.bukkit.craftbukkit.v1_20_R3.block.data.CraftBlockData;
import org.bukkit.plugin.java.JavaPlugin;

/** Uses server internals the way NMS plugins do, and reports what worked. */
public final class NmsProbe extends JavaPlugin {
    @Override
    public void onEnable() {
        Bukkit.getScheduler().runTask(this, () -> {
            try {
                run();
                getLogger().info("NMS_PROBE PASS");
            } catch (Throwable error) {
                error.printStackTrace();
                getLogger().severe("NMS_PROBE FAIL " + error);
            }
        });
    }

    private void run() throws ReflectiveOperationException {
        MinecraftServer server = ((CraftServer) Bukkit.getServer()).getServer();
        check(server.ak == Thread.currentThread(), "tasks run on the NMS server thread");

        Field tickTimes = MinecraftServer.class.getDeclaredField("ac");
        tickTimes.setAccessible(true);
        check(((long[]) tickTimes.get(server)).length > 0, "private NMS field is readable");

        World world = Bukkit.getWorlds().get(0);
        WorldServer handle = ((CraftWorld) world).getHandle();
        Block block = world.getBlockAt(world.getSpawnLocation().getBlockX(), 300, world.getSpawnLocation().getBlockZ());
        BlockPosition position = new BlockPosition(block.getX(), block.getY(), block.getZ());

        IBlockData diamond = ((CraftBlockData) Material.DIAMOND_BLOCK.createBlockData()).getState();
        check(handle.a(position, diamond, 3), "NMS block write is accepted");
        check(block.getType() == Material.DIAMOND_BLOCK, "Bukkit sees the NMS write");

        block.setType(Material.GOLD_BLOCK);
        IBlockData gold = ((CraftBlockData) Material.GOLD_BLOCK.createBlockData()).getState();
        check(handle.a_(position) == gold, "NMS sees the Bukkit write");
        block.setType(Material.AIR);
    }

    private void check(boolean ok, String what) {
        if (!ok) throw new AssertionError(what);
        getLogger().info("ok: " + what);
    }
}
