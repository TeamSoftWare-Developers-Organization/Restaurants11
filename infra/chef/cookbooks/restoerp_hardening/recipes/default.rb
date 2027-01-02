# تصليب نظام Linux وتثبيت Lynis وأدوات الحماية الأساسية

package %w(lynis unattended-upgrades fail2ban auditd) do
  action :install
end

# 1. تصليب SSH (منع root وكلمات المرور)
file '/etc/ssh/sshd_config.d/99-restoerp-hardening.conf' do
  content <<~CONF
    PermitRootLogin no
    PasswordAuthentication no
    ChallengeResponseAuthentication no
    PubkeyAuthentication yes
    X11Forwarding no
    MaxAuthTries 3
    ClientAliveInterval 300
    ClientAliveCountMax 2
  CONF
  mode '0600'
  notifies :restart, 'service[ssh]', :delayed
end

service 'ssh' do
  action [:enable, :start]
end

# 2. تصليب النواة (sysctl)
file '/etc/sysctl.d/99-restoerp-security.conf' do
  content <<~SYSCTL
    kernel.randomize_va_space = 2
    kernel.kptr_restrict = 2
    kernel.dmesg_restrict = 1
    fs.suid_dumpable = 0
    net.ipv4.tcp_syncookies = 1
    net.ipv4.conf.all.rp_filter = 1
    net.ipv4.conf.all.accept_redirects = 0
    net.ipv4.conf.all.send_redirects = 0
  SYSCTL
  mode '0644'
  notifies :run, 'execute[apply_sysctl]', :immediately
end

execute 'apply_sysctl' do
  command 'sysctl --system'
  action :nothing
end
