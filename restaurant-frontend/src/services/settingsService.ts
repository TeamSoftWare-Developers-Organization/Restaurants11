import api from '@/lib/api';

export interface RestaurantSettings {
    name: string;
    owner_name?: string;
    logo?: string;
    address?: string;
    phone?: string;
    secondary_phone?: string;
    email?: string;
    tax_number?: string;
    commercial_record?: string;
    bio?: string;
    website?: string;
    currency: string;
    tax_rate: number;
    invoice_footer_message?: string;
    is_delivery_enabled: boolean;
    default_delivery_fee: number;

    // Invoice & Printing Customizations
    sales_invoice_template?: 'thermal_80mm' | 'thermal_58mm' | 'detailed_a4';
    purchase_invoice_template?: 'classic_clean' | 'corporate_table';
    purchase_return_template?: 'standard_voucher' | 'detailed_voucher';
    auto_print_on_checkout?: boolean;
    show_logo_sales?: boolean;
    show_logo_purchases?: boolean;
    show_logo_returns?: boolean;
    show_qr_code?: boolean;
    sales_invoice_terms?: string;
    purchase_invoice_terms?: string;
    purchase_return_terms?: string;

    // Biometric Device Network Configuration (SuperDev exclusive)
    biometric_device_ip?: string;
    biometric_device_port?: number;

    // Attendance & Penalty Policy (Admin Policy)
    default_work_start_time?: string;
    default_work_end_time?: string;
    default_late_grace_period_minutes?: number;
    default_late_deduction_amount?: number;
    default_absence_deduction_amount?: number;
}

export interface ChangelogEntry {
    version: string;
    date: string;
    title: string;
    highlights: string[];
}

export interface SystemUpdateInfo {
    current_version: string;
    latest_version: string;
    update_available: boolean;
    status: 'up_to_date' | 'update_available' | 'offline';
    github_connected: boolean;
    github_repo: string;
    latest_commit_sha?: string | null;
    latest_commit_message?: string | null;
    latest_build_url?: string | null;
    error_detail?: string | null;
    channel: string;
    environment: 'desktop' | 'web';
    database_engine: string;
    release_name: string;
    release_notes: string;
    published_at?: string | null;
    download_url: string;
    actions_url: string;
    checked_at: string;
    message: string;
    changelog: ChangelogEntry[];
}

export interface ApplyMigrationsResult {
    success: boolean;
    message: string;
    details?: string | null;
    database_engine: string;
}

export const settingsService = {
    getSettings: async (): Promise<RestaurantSettings> => {
        const response = await api.get('/settings/');
        return response.data;
    },
    updateSettings: async (data: RestaurantSettings): Promise<RestaurantSettings> => {
        const response = await api.put('/settings/', data);
        return response.data;
    },
    uploadLogo: async (file: File): Promise<RestaurantSettings> => {
        const formData = new FormData();
        formData.append('file', file);
        const response = await api.post('/settings/logo/', formData, {
            headers: {
                'Content-Type': 'multipart/form-data',
            },
        });
        return response.data;
    },
    removeLogo: async (): Promise<RestaurantSettings> => {
        const response = await api.delete('/settings/logo/');
        return response.data;
    },
    checkSystemUpdates: async (): Promise<SystemUpdateInfo> => {
        const response = await api.get('/settings/updates/check/', { timeout: 10000 });
        return response.data;
    },
    applyDatabaseMigrations: async (): Promise<ApplyMigrationsResult> => {
        const response = await api.post('/settings/updates/apply-migrations/', {}, { timeout: 30000 });
        return response.data;
    },
};
