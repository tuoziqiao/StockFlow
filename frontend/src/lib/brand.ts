import { createContext, useContext } from 'react'

export const BrandName = createContext('StockFlow')
export function useBrand() {
  return useContext(BrandName)
}
